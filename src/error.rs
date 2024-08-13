use thiserror::Error;

#[derive(Error, Debug)]
pub enum SecretError {
    #[error("Failed to fetch secret: {0}")]
    FetchError(String),
    #[error("Failed to parse secret: {0}")]
    ParseError(String),
    #[error("AWS Secrets Manager error: {0}")]
    SecretsManagerError(
        #[from]
        aws_sdk_secretsmanager::error::SdkError<
            aws_sdk_secretsmanager::operation::get_secret_value::GetSecretValueError,
        >,
    ),
    #[error("AWS SSM error: {0}")]
    SsmError(
        #[from]
        aws_sdk_ssm::error::SdkError<aws_sdk_ssm::operation::get_parameter::GetParameterError>,
    ),
}
