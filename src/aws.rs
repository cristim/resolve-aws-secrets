use anyhow::Result;
use async_trait::async_trait;
use aws_config::meta::region::RegionProviderChain;
use aws_sdk_secretsmanager::Client as SecretsManagerClient;
use aws_sdk_ssm::Client as SsmClient;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

#[async_trait]
pub trait AwsClient: Send + Sync {
    async fn get_secret(&self, secret_id: &str) -> Result<String>;
    async fn get_parameter(&self, name: &str, with_decryption: bool) -> Result<String>;
}

pub struct AwsClientImpl {
    sm_client: SecretsManagerClient,
    ssm_client: SsmClient,
}

#[async_trait]
pub trait AwsClientFactory: Send + Sync {
    async fn get_client(&self, region: Option<String>) -> Result<Arc<dyn AwsClient>>;
}

impl AwsClientImpl {
    pub async fn new(region: Option<String>) -> Result<Self> {
        let region_provider =
            RegionProviderChain::first_try(region.map(aws_sdk_secretsmanager::config::Region::new))
                .or_default_provider()
                .or_else(aws_sdk_secretsmanager::config::Region::new("us-east-1"));

        let config = aws_config::defaults(aws_config::BehaviorVersion::latest())
            .region(region_provider)
            .load()
            .await;

        Ok(Self {
            sm_client: SecretsManagerClient::new(&config),
            ssm_client: SsmClient::new(&config),
        })
    }
}

#[async_trait]
impl AwsClient for AwsClientImpl {
    async fn get_secret(&self, secret_id: &str) -> Result<String> {
        let resp = self
            .sm_client
            .get_secret_value()
            .secret_id(secret_id)
            .send()
            .await?;
        resp.secret_string()
            .ok_or_else(|| anyhow::anyhow!("Secret value is not a string"))
            .map(|s| s.to_string())
    }

    async fn get_parameter(&self, name: &str, with_decryption: bool) -> Result<String> {
        let resp = self
            .ssm_client
            .get_parameter()
            .name(name)
            .with_decryption(with_decryption)
            .send()
            .await?;
        resp.parameter()
            .and_then(|p| p.value())
            .ok_or_else(|| anyhow::anyhow!("Parameter value is empty"))
            .map(|s| s.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // use aws_sdk_secretsmanager::error::SdkError;
    // use aws_sdk_secretsmanager::operation::get_secret_value::GetSecretValueError;
    // use aws_sdk_ssm::operation::get_parameter::GetParameterError;
    use mockall::mock;
    use mockall::predicate::*;

    mock! {
        pub AwsClient {}
        #[async_trait]
        impl AwsClient for AwsClient {
            async fn get_secret(&self, secret_id: &str) -> Result<String>;
            async fn get_parameter(&self, name: &str, with_decryption: bool) -> Result<String>;
        }
    }

    #[tokio::test]
    async fn test_aws_client_impl_get_secret() {
        let mock_sm_client = aws_sdk_secretsmanager::Client::new(
            &aws_sdk_secretsmanager::config::Config::builder()
                .region(aws_sdk_secretsmanager::config::Region::new("us-west-2"))
                .build(),
        );

        let mock_ssm_client = aws_sdk_ssm::Client::new(
            &aws_sdk_ssm::config::Config::builder()
                .region(aws_sdk_ssm::config::Region::new("us-west-2"))
                .build(),
        );

        let client = AwsClientImpl {
            sm_client: mock_sm_client,
            ssm_client: mock_ssm_client,
        };

        let secret_id = "test-secret";
        let secret_value = "test-value";

        let result = client.get_secret(secret_id).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), secret_value);
    }

    #[tokio::test]
    async fn test_aws_client_impl_get_parameter() {
        let mock_sm_client = aws_sdk_secretsmanager::Client::new(
            &aws_sdk_secretsmanager::config::Config::builder()
                .region(aws_sdk_secretsmanager::config::Region::new("us-west-2"))
                .build(),
        );

        let mock_ssm_client = aws_sdk_ssm::Client::new(
            &aws_sdk_ssm::config::Config::builder()
                .region(aws_sdk_ssm::config::Region::new("us-west-2"))
                .build(),
        );

        let client = AwsClientImpl {
            sm_client: mock_sm_client,
            ssm_client: mock_ssm_client,
        };

        let parameter_name = "test-parameter";
        let parameter_value = "test-value";

        let result = client.get_parameter(parameter_name, true).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), parameter_value);
    }
}
