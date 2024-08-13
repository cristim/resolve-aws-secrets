use anyhow::Result;
use std::process::Command;

pub async fn run_program(
    program: &str,
    args: &[String],
    env_vars: Vec<(String, String)>,
) -> Result<i32> {
    let status = Command::new(program).args(args).envs(env_vars).status()?;

    Ok(status.code().unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_run_program() {
        let program = "echo";
        let args = vec!["Hello, World!".to_string()];
        let env_vars = vec![("TEST_ENV".to_string(), "test_value".to_string())];

        let exit_code = run_program(program, &args, env_vars).await.unwrap();
        assert_eq!(exit_code, 0);
    }
}
