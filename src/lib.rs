pub mod aws;
pub mod error;
pub mod execution;
pub mod secret;

use anyhow::Result;
use aws::AwsClientFactory;
use execution::run_program;
use secret::{gather_secret_definitions, resolve_secrets};

pub async fn resolve_and_run(program: &str, args: &[String]) -> Result<i32> {
    let aws_client_factory = AwsClientFactory::new().await?;
    let secret_definitions = gather_secret_definitions().await?;
    let resolved_secrets = resolve_secrets(&aws_client_factory, secret_definitions).await?;
    run_program(program, args, resolved_secrets).await
}
