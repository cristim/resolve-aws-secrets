use anyhow::Result;
use clap::Parser;
use resolve_aws_secrets::resolve_and_run;
use tracing::info;

#[derive(Parser)]
#[command(author, version, about, long_about = None)]
struct Cli {
    #[arg(short, long)]
    program: String,

    #[arg(short, long)]
    args: Vec<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();

    let cli = Cli::parse();
    info!("Running program: {} with args: {:?}", cli.program, cli.args);

    let exit_code = resolve_and_run(&cli.program, &cli.args).await?;
    std::process::exit(exit_code);
}
