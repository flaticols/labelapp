mod cli;

use clap::Parser as _;
use std::process::ExitCode;

fn main() -> ExitCode {
    env_logger::init();
    if let Some(command) = cli::Cli::parse().command {
        if let Err(err) = command.run() {
            eprintln!("labelapp: {err}");
            return ExitCode::FAILURE;
        }
    } else {
        labelapp_ui::run();
    }
    ExitCode::SUCCESS
}
