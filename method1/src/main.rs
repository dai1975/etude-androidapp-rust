use clap::Parser;
use std::process::ExitCode;

pub mod method1;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct MainArgs {
    #[arg(short, long)]
    mode: Option<String>,
}

fn main() -> ExitCode {
    let args = MainArgs::parse();

    if let Some(mode) = args.mode {
        method1::run(mode);
        ExitCode::SUCCESS
    } else {
        eprintln!("Error: --mode (host or client) is required for method 1.");
        ExitCode::from(1)
    }
}
