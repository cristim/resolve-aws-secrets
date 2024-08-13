use crate::aws::{AwsClient, AwsClientFactory};
use anyhow::Result;

use futures::future::join_all;
use serde_json::Value;
use std::env;

#[derive(Debug, Clone)]
pub enum SecretType {
    SecretsManagerArn(String),
    SsmArn(String),
    SsmName(String),
    JsonValue(String),
}

pub async fn gather_secret_definitions() -> Result<Vec<(String, SecretType)>> {
    let mut secrets = Vec::new();

    if let Ok(param_name) = env::var("SECRETS_PARAMETER") {
        let aws_client = AwsClientFactory::new().await?.get_client(None).await?;
        let json_str = aws_client.get_parameter(&param_name, true).await?;
        let json: Value = serde_json::from_str(&json_str)?;

        if let Value::Object(map) = json {
            for (key, value) in map {
                if let Value::String(secret_value) = value {
                    secrets.push((key, SecretType::JsonValue(secret_value)));
                }
            }
        } else {
            return Err(anyhow::anyhow!("JSON is not an object"));
        }
    }

    secrets.extend(env::vars().filter_map(|(key, value)| {
        if key.starts_with("SECRET_ARN_") {
            Some((key[11..].to_string(), determine_secret_type(&value)))
        } else if key.starts_with("SECRET_NAME_") {
            Some((key[12..].to_string(), SecretType::SsmName(value)))
        } else if key.starts_with("SECRET_") {
            Some((key[7..].to_string(), determine_secret_type(&value)))
        } else {
            None
        }
    }));

    Ok(secrets)
}

fn determine_secret_type(value: &str) -> SecretType {
    if value.starts_with("arn:") {
        let parts: Vec<&str> = value.split(':').collect();
        if parts.len() >= 6 {
            match parts[2] {
                "secretsmanager" => SecretType::SecretsManagerArn(value.to_string()),
                "ssm" => SecretType::SsmArn(value.to_string()),
                _ => SecretType::SsmName(value.to_string()),
            }
        } else {
            SecretType::SsmName(value.to_string())
        }
    } else {
        SecretType::SsmName(value.to_string())
    }
}

fn parse_region_from_arn(arn: &str) -> Option<String> {
    arn.split(':').nth(3).map(String::from)
}

pub async fn resolve_secrets(
    aws_client_factory: &dyn AwsClientFactory,
    secrets: Vec<(String, SecretType)>,
) -> Result<Vec<(String, String)>> {
    let futures = secrets.into_iter().map(|(key, secret_type)| async move {
        let region = match &secret_type {
            SecretType::SecretsManagerArn(arn) | SecretType::SsmArn(arn) => {
                parse_region_from_arn(arn)
            }
            _ => None,
        };
        let aws_client = aws_client_factory.get_client(region).await?;

        let value = match secret_type {
            SecretType::SecretsManagerArn(arn) => aws_client.get_secret(&arn).await?,
            SecretType::SsmArn(arn) => aws_client.get_parameter(&arn, true).await?,
            SecretType::SsmName(name) => aws_client.get_parameter(&name, true).await?,
            SecretType::JsonValue(value) => value,
        };
        Ok((key, value))
    });

    join_all(futures).await.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aws::AwsClient;
    use async_trait::async_trait;
    use mockall::mock;
    use std::sync::Arc;

    mock! {
        pub AwsClient {}
        #[async_trait]
        impl AwsClient for AwsClient {
            async fn get_secret(&self, secret_id: &str) -> Result<String>;
            async fn get_parameter(&self, name: &str, with_decryption: bool) -> Result<String>;
        }
    }

    struct MockAwsClientFactory;

    #[async_trait]
    impl AwsClientFactory for MockAwsClientFactory {
        async fn get_client(&self, _region: Option<String>) -> Result<Arc<dyn AwsClient>> {
            let mut mock_client = MockAwsClient::new();
            mock_client
                .expect_get_secret()
                .returning(|_| Ok("db_password_value".to_string()));
            mock_client
                .expect_get_parameter()
                .returning(|_, _| Ok("api_key_value".to_string()));
            Ok(Arc::new(mock_client))
        }
    }
    #[tokio::test]
    async fn test_gather_secret_definitions() {
        env::set_var(
            "SECRET_ARN_DB_PASSWORD",
            "arn:aws:secretsmanager:us-west-2:123456789012:secret:mydbpassword",
        );
        env::set_var("SECRET_NAME_API_KEY", "/my/ssm/parameter");
        env::set_var("SECRET_JSON_CONFIG", "{\"key\": \"value\"}");

        let secrets = gather_secret_definitions().await.unwrap();

        assert_eq!(secrets.len(), 3);
        assert!(secrets
            .iter()
            .any(|(name, secret_type)| name == "DB_PASSWORD"
                && matches!(secret_type, SecretType::SecretsManagerArn(_))));
        assert!(secrets.iter().any(|(name, secret_type)| name == "API_KEY"
            && matches!(secret_type, SecretType::SsmName(_))));
        assert!(secrets
            .iter()
            .any(|(name, secret_type)| name == "JSON_CONFIG"
                && matches!(secret_type, SecretType::JsonValue(_))));

        env::remove_var("SECRET_ARN_DB_PASSWORD");
        env::remove_var("SECRET_NAME_API_KEY");
        env::remove_var("SECRET_JSON_CONFIG");
    }

    #[tokio::test]
    async fn test_resolve_secrets() {
        struct MockAwsClientFactory;

        #[async_trait]
        impl AwsClientFactory for MockAwsClientFactory {
            async fn get_client(&self, _region: Option<String>) -> Result<Arc<dyn AwsClient>> {
                let mut mock_client = MockAwsClient::new();
                mock_client
                    .expect_get_secret()
                    .returning(|_| Ok("db_password_value".to_string()));
                mock_client
                    .expect_get_parameter()
                    .returning(|_, _| Ok("api_key_value".to_string()));
                Ok(Arc::new(mock_client))
            }
        }

        let mock_factory = MockAwsClientFactory;

        let secrets = vec![
            (
                "DB_PASSWORD".to_string(),
                SecretType::SecretsManagerArn(
                    "arn:aws:secretsmanager:us-west-2:123456789012:secret:mydbpassword".to_string(),
                ),
            ),
            (
                "API_KEY".to_string(),
                SecretType::SsmName("/my/ssm/parameter".to_string()),
            ),
            (
                "JSON_CONFIG".to_string(),
                SecretType::JsonValue("{\"key\": \"value\"}".to_string()),
            ),
        ];

        let resolved_secrets = resolve_secrets(&mock_factory, secrets).await.unwrap();

        assert_eq!(resolved_secrets.len(), 3);
        assert!(resolved_secrets
            .iter()
            .any(|(name, value)| name == "DB_PASSWORD" && value == "db_password_value"));
        assert!(resolved_secrets
            .iter()
            .any(|(name, value)| name == "API_KEY" && value == "api_key_value"));
        assert!(resolved_secrets
            .iter()
            .any(|(name, value)| name == "JSON_CONFIG" && value == "{\"key\": \"value\"}"));
    }
}
