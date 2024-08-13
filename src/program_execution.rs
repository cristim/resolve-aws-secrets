use std::process::{Command, ExitStatus};

pub fn run_program(
    program: &str,
    args: &[String],
    env_vars: Vec<(String, String)>,
) -> Result<ExitStatus, std::io::Error> {
    Command::new(program).args(args).envs(env_vars).status()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_run_program() {
        let program = "echo";
        let args = vec!["Hello, World!".to_string()];
        let env_vars = vec![("TEST_ENV".to_string(), "test_value".to_string())];

        let status = run_program(program, &args, env_vars).unwrap();
        assert!(status.success());
    }

    #[test]
    fn test_run_program_error_handling() {
        let program = "non_existent_program";
        let args = vec![];
        let env_vars = vec![];

        let result = run_program(program, &args, env_vars);
        assert!(result.is_err());
    }
}
