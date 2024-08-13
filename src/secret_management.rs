use futures::future::join_all;
use std::collections::HashMap;
use std::env;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::aws_clients::{setup_aws_clients, SecretsManagerClientTrait, SsmClientTrait};

#[derive(Debug, Clone)]
pub enum SecretType {
    SecretsManagerArn(String),
    SsmArn(String),
    Name(String),
}

pub fn gather_secret_definitions() -> Vec<(String, SecretType)> {
    env::vars()
        .filter_map(|(key, value)| {
            if key.starts_with("SECRET_ARN_") {
                Some((key[11..].to_string(), determine_secret_type(&value)))
            } else if key.starts_with("SECRET_NAME_") {
                Some((key[12..].to_string(), SecretType::Name(value)))
            } else if key.starts_with("SECRET_") {
                Some((key[7..].to_string(), determine_secret_type(&value)))
            } else {
                None
            }
        })
        .collect()
}

fn determine_secret_type(value: &str) -> SecretType {
    if value.starts_with("arn:") {
        let parts: Vec<&str> = value.split(':').collect();
        if parts.len() >= 6 {
            match parts[2] {
                "secretsmanager" => SecretType::SecretsManagerArn(value.to_string()),
                "ssm" => SecretType::SsmArn(value.to_string()),
                _ => SecretType::Name(value.to_string()),
            }
        } else {
            SecretType::Name(value.to_string())
        }
    } else {
        SecretType::Name(value.to_string())
    }
}

fn parse_region_from_arn(arn: &str) -> Option<String> {
    arn.split(':').nth(3).map(String::from)
}

pub async fn fetch_secret_values(
    secrets: Vec<(String, SecretType)>,
) -> Result<Vec<(String, String)>, anyhow::Error> {
    let (default_sm_client, default_ssm_client) = setup_aws_clients(None).await;
    let region_clients: Arc<
        Mutex<HashMap<String, (Arc<dyn SecretsManagerClientTrait>, Arc<dyn SsmClientTrait>)>>,
    > = Arc::new(Mutex::new(HashMap::new()));

    let futures = secrets.into_iter().map(|(key, secret_type)| {
        let default_sm_client = Arc::clone(&default_sm_client);
        let default_ssm_client = Arc::clone(&default_ssm_client);
        let region_clients = Arc::clone(&region_clients);
        async move {
            let (sm_client, ssm_client) = match &secret_type {
                SecretType::SecretsManagerArn(arn) | SecretType::SsmArn(arn) => {
                    if let Some(region) = parse_region_from_arn(arn) {
                        let mut clients = region_clients.lock().await;
                        if let Some(cached_clients) = clients.get(&region) {
                            cached_clients.clone()
                        } else {
                            let (sm, ssm) = setup_aws_clients(Some(&region)).await;
                            clients.insert(region, (sm.clone(), ssm.clone()));
                            (sm, ssm)
                        }
                    } else {
                        (
                            Arc::clone(&default_sm_client),
                            Arc::clone(&default_ssm_client),
                        )
                    }
                }
                SecretType::Name(_) => (
                    Arc::clone(&default_sm_client),
                    Arc::clone(&default_ssm_client),
                ),
            };

            // Use the trait method `get_secret_value` for SecretsManager and `get_parameter` for SSM
            let secret_value = match &secret_type {
                SecretType::SecretsManagerArn(arn) => {
                    sm_client.get_secret_value(arn.to_string()).await?
                }
                SecretType::SsmArn(arn) | SecretType::Name(arn) => {
                    ssm_client.get_parameter(arn.to_string(), true).await?
                }
            };
            Ok((key, secret_value))
        }
    });

    join_all(futures)
        .await
        .into_iter()
        .collect::<Result<Vec<_>, anyhow::Error>>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_region_from_arn() {
        let arn = "arn:aws:secretsmanager:us-west-2:123456789012:secret:mydbpassword";
        assert_eq!(parse_region_from_arn(arn), Some("us-west-2".to_string()));

        let invalid_arn = "invalid:arn:format";
        assert_eq!(parse_region_from_arn(invalid_arn), None);
    }

    #[test]
    fn test_determine_secret_type() {
        let sm_arn = "arn:aws:secretsmanager:us-west-2:123456789012:secret:mydbpassword";
        let ssm_arn = "arn:aws:ssm:us-west-2:123456789012:parameter/myparameter";
        let name = "mysecret";

        match determine_secret_type(sm_arn) {
            SecretType::SecretsManagerArn(_) => {}
            _ => panic!("Expected SecretsManagerArn"),
        }

        match determine_secret_type(ssm_arn) {
            SecretType::SsmArn(_) => {}
            _ => panic!("Expected SsmArn"),
        }

        match determine_secret_type(name) {
            SecretType::Name(_) => {}
            _ => panic!("Expected Name"),
        }
    }

    #[test]
    fn test_collect_secrets() {
        // Clear any existing environment variables that might interfere with the test
        for (key, _) in env::vars() {
            if key.starts_with("SECRET_") {
                env::remove_var(&key);
            }
        }

        env::set_var(
            "SECRET_ARN_DB_PASSWORD",
            "arn:aws:secretsmanager:us-west-2:123456789012:secret:mydbpassword",
        );
        env::set_var("SECRET_NAME_API_KEY", "myapikey");
        env::set_var(
            "SECRET_MIXED_ARN",
            "arn:aws:ssm:us-east-1:123456789012:parameter/mixedarn",
        );
        env::set_var("SECRET_MIXED_NAME", "mixedname");
        env::set_var("SECRET_MIXED", "mixed_secret");
        env::set_var("NOT_A_SECRET", "this should be ignored");

        let secrets = gather_secret_definitions();

        assert_eq!(secrets.len(), 5, "Expected 5 secrets, found: {:?}", secrets);
        assert!(secrets.iter().any(|(key, secret_type)| key == "DB_PASSWORD"
            && matches!(secret_type, SecretType::SecretsManagerArn(_))));
        assert!(secrets.iter().any(
            |(key, secret_type)| key == "API_KEY" && matches!(secret_type, SecretType::Name(_))
        ));
        assert!(secrets
            .iter()
            .any(|(key, secret_type)| key == "MIXED_ARN"
                && matches!(secret_type, SecretType::SsmArn(_))));
        assert!(secrets
            .iter()
            .any(|(key, secret_type)| key == "MIXED_NAME"
                && matches!(secret_type, SecretType::Name(_))));
        assert!(
            secrets
                .iter()
                .any(|(key, secret_type)| key == "MIXED"
                    && matches!(secret_type, SecretType::Name(_)))
        );

        // Clean up environment variables
        env::remove_var("SECRET_ARN_DB_PASSWORD");
        env::remove_var("SECRET_NAME_API_KEY");
        env::remove_var("SECRET_MIXED_ARN");
        env::remove_var("SECRET_MIXED_NAME");
        env::remove_var("SECRET_MIXED");
        env::remove_var("NOT_A_SECRET");
    }
}
