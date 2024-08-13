use anyhow::Result;

use resolve_aws_secrets::{
    aws::{AwsClient, AwsClientFactory},
    execution::run_program,
    secret::{gather_secret_definitions, resolve_secrets},
};
use std::{env, sync::Arc};

struct MockAwsClientFactory;

#[async_trait::async_trait]
impl AwsClientFactory for MockAwsClientFactory {
    async fn get_client(&self, _region: Option<String>) -> Result<Arc<dyn AwsClient>> {
        let mut mock_client = MockAwsClient::new();
        mock_client
            .expect_get_secret()
            .returning(|_| Ok("mock_secret_value".to_string()));
        mock_client
            .expect_get_parameter()
            .returning(|_, _| Ok("mock_parameter_value".to_string()));
        Ok(Arc::new(mock_client))
    }
}

#[tokio::test]
async fn test_end_to_end_workflow() {
    // Set up test environment variables
    env::set_var(
        "SECRET_ARN_TEST",
        "arn:aws:secretsmanager:us-west-2:123456789012:secret:test",
    );
    env::set_var("SECRET_NAME_TEST", "test_secret_name");
    env::set_var("SECRET_JSON_TEST", "{\"key\": \"value\"}");

    let mock_factory = MockAwsClientFactory;

    // Gather secret definitions
    let secrets = gather_secret_definitions().await.unwrap();

    // Resolve secrets
    let resolved_secrets = resolve_secrets(&mock_factory, secrets).await.unwrap();

    // Verify resolved secrets
    assert_eq!(resolved_secrets.len(), 3);
    assert!(resolved_secrets
        .iter()
        .any(|(key, value)| key == "TEST" && value == "mock_secret_value"));
    assert!(resolved_secrets
        .iter()
        .any(|(key, value)| key == "TEST" && value == "mock_parameter_value"));
    assert!(resolved_secrets
        .iter()
        .any(|(key, value)| key == "JSON_TEST" && value == "{\"key\": \"value\"}"));

    // Run a test program with the resolved secrets
    let program = "echo";
    let args = vec!["Hello, World!".to_string()];
    let exit_code = run_program(program, &args, resolved_secrets).await.unwrap();

    assert_eq!(exit_code, 0);

    // Clean up
    env::remove_var("SECRET_ARN_TEST");
    env::remove_var("SECRET_NAME_TEST");
    env::remove_var("SECRET_JSON_TEST");
}

#[tokio::test]
async fn test_error_handling() {
    struct ErrorMockAwsClientFactory;

    #[async_trait::async_trait]
    impl AwsClientFactory for ErrorMockAwsClientFactory {
        async fn get_client(&self, _region: Option<String>) -> Result<Arc<dyn AwsClient>> {
            let mut mock_client = MockAwsClient::new();
            mock_client
                .expect_get_secret()
                .returning(|_| Err(anyhow::anyhow!("Mock secret error")));
            mock_client
                .expect_get_parameter()
                .returning(|_, _| Err(anyhow::anyhow!("Mock parameter error")));
            Ok(Arc::new(mock_client))
        }
    }

    env::set_var(
        "SECRET_ARN_TEST",
        "arn:aws:secretsmanager:us-west-2:123456789012:secret:test",
    );
    env::set_var("SECRET_NAME_TEST", "test_secret_name");

    let mock_factory = ErrorMockAwsClientFactory;

    let secrets = gather_secret_definitions().await.unwrap();
    let result = resolve_secrets(&mock_factory, secrets).await;

    assert!(result.is_err());

    env::remove_var("SECRET_ARN_TEST");
    env::remove_var("SECRET_NAME_TEST");
}
