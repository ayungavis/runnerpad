mod doctor;
mod error;
mod list;

use std::{
    env,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

use clap::{Parser, Subcommand};
use error::CliError;
use runner_adapters::{GitHubApi, RunnerHome};

#[derive(Debug, Parser)]
#[command(name = "runnerpad", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    #[command(about = "Check this machine and every runner, and print how to fix problems")]
    Doctor {
        #[arg(long, help = "Print JSON for scripts and agents")]
        json: bool,
    },
    #[command(about = "Show every runner, its state on GitHub, its service and its disk use")]
    List {
        #[arg(long, help = "Print JSON for scripts and agents")]
        json: bool,
    },
}

fn main() -> ExitCode {
    match run(&Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = report(error);
            ExitCode::FAILURE
        }
    }
}

fn report(error: CliError) -> io::Result<()> {
    let mut stderr = io::stderr().lock();
    match error {
        CliError::ProblemsFound(_) => writeln!(stderr, "runnerpad: {error}"),
        error => writeln!(stderr, "{:?}", miette::Report::new(error)),
    }
}

fn run(cli: &Cli) -> Result<(), CliError> {
    match cli.command {
        Command::Doctor { json } => doctor::run(&runner_home()?, github(), json)?,
        Command::List { json } => list::run(&runner_home()?, &github()?, json)?,
    }
    Ok(())
}

fn runner_home() -> Result<RunnerHome, CliError> {
    env::var_os("RUNNERPAD_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|home| home.join(".runnerpad")))
        .map(RunnerHome::new)
        .ok_or(CliError::NoHome)
}

fn github() -> Result<GitHubApi, CliError> {
    let url = env::var("GITHUB_API_URL").unwrap_or_else(|_| "https://api.github.com".to_owned());
    let token = runner_adapters::github_token()?;
    Ok(GitHubApi::new(&url, token)?)
}
