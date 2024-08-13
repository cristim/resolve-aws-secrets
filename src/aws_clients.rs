use async_trait::async_trait;
use aws_config::meta::region::RegionProviderChain;
use aws_sdk_secretsmanager::Client as SecretsManagerClient;
use aws_sdk_ssm::Client as SsmClient;
use aws_types::region::Region;
use std::sync::Arc;
use tracing;

use crate::error::SecretError;

pub async fn setup_secrets_manager_client(
    region: Option<&str>,
) -> Arc<dyn SecretsManagerClientTrait> {
    let region_provider = region.map_or_else(RegionProviderChain::default_provider, |r| {
        RegionProviderChain::first_try(Region::new(r.to_string()))
    });
    let config = aws_config::defaults(aws_config::BehaviorVersion::latest())
        .region(region_provider)
        .load()
        .await;
    Arc::new(SecretsManagerClient::new(&config))
}

pub async fn setup_ssm_client(region: Option<&str>) -> Arc<dyn SsmClientTrait> {
    let region_provider = region.map_or_else(RegionProviderChain::default_provider, |r| {
        RegionProviderChain::first_try(Region::new(r.to_string()))
    });
    let config = aws_config::defaults(aws_config::BehaviorVersion::latest())
        .region(region_provider)
        .load()
        .await;
    Arc::new(SsmClient::new(&config))
}

pub async fn setup_aws_clients(
    region: Option<&str>,
) -> (Arc<dyn SecretsManagerClientTrait>, Arc<dyn SsmClientTrait>) {
    let sm_client = setup_secrets_manager_client(region).await;
    let ssm_client = setup_ssm_client(region).await;
    (sm_client, ssm_client)
}

#[async_trait]
pub trait SecretsManagerClientTrait {
    async fn get_secret_value(&self, secret_id: String) -> Result<String, SecretError>;
}

#[async_trait]
pub trait SsmClientTrait {
    async fn get_parameter(
        &self,
        name: String,
        with_decryption: bool,
    ) -> Result<String, SecretError>;
}

#[async_trait]
impl SecretsManagerClientTrait for SecretsManagerClient {
    async fn get_secret_value(&self, secret_id: String) -> Result<String, SecretError> {
        tracing::info!(secret_id = ?secret_id, "Fetching secret value");
        let resp = self
            .get_secret_value()
            .secret_id(secret_id.clone())
            .send()
            .await?;
        resp.secret_string.ok_or_else(|| {
            SecretError::ParseError(format!(
                "Secret value is not a string for secret_id: {}",
                secret_id
            ))
        })
    }
}

#[async_trait]
impl SsmClientTrait for SsmClient {
    async fn get_parameter(
        &self,
        name: String,
        with_decryption: bool,
    ) -> Result<String, SecretError> {
        tracing::info!(parameter_name = ?name, "Fetching SSM parameter value");
        let resp = self
            .get_parameter()
            .name(name.clone())
            .with_decryption(with_decryption)
            .send()
            .await?;
        resp.parameter
            .and_then(|p| p.value().map(|s| s.to_string()))
            .ok_or_else(|| {
                SecretError::ParseError(format!(
                    "Parameter value is empty for parameter_name: {}",
                    name
                ))
            })
    }
}

#[async_trait]
impl<T: SecretsManagerClientTrait + Send + Sync> SecretsManagerClientTrait for Arc<T> {
    async fn get_secret_value(&self, secret_id: String) -> Result<String, SecretError> {
        self.as_ref().get_secret_value(secret_id).await
    }
}

#[async_trait]
impl<T: SsmClientTrait + Send + Sync> SsmClientTrait for Arc<T> {
    async fn get_parameter(
        &self,
        name: String,
        with_decryption: bool,
    ) -> Result<String, SecretError> {
        self.as_ref().get_parameter(name, with_decryption).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_setup_aws_clients() {
        let (sm_client, ssm_client) = setup_aws_clients(Some("us-west-2")).await;
        assert!(Arc::strong_count(&sm_client) == 1);
        assert!(Arc::strong_count(&ssm_client) == 1);

        let (default_sm_client, default_ssm_client) = setup_aws_clients(None).await;
        assert!(Arc::strong_count(&default_sm_client) == 1);
        assert!(Arc::strong_count(&default_ssm_client) == 1);
    }
}
