mod add;
mod doctor;
mod error;
mod list;
mod remove;
mod service;
mod up;
mod update;

use std::{
    env,
    io::{self, Write},
    path::{self, PathBuf},
    process::ExitCode,
    time::Duration,
};

use clap::{Args, Parser, Subcommand};
use error::CliError;
use miette::MietteHandlerOpts;
use runner::{Platform, RepoName};
use runner_adapters::{GitHubApi, RunnerHome, current_repo, is_root};

#[derive(Debug, Parser)]
#[command(name = "runnerpad", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    #[command(about = "Register a runner for a repo")]
    Add {
        #[arg(value_name = "OWNER/REPO", value_parser = RepoName::parse)]
        repo: RepoName,
        #[arg(
            long,
            help = "Accept that strangers' pull requests could run code on this machine"
        )]
        allow_public: bool,
    },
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
    #[command(about = "Unregister a runner and delete its folder, including its checkouts")]
    Remove {
        #[arg(value_name = "OWNER/REPO", value_parser = RepoName::parse)]
        repo: RepoName,
        #[arg(
            long,
            help = "Skip GitHub, for a repo that is gone or that you cannot reach"
        )]
        local: bool,
    },
    #[command(about = "Install the login service if needed, then start it")]
    Start(Target),
    #[command(about = "Run in this terminal instead of as a service")]
    Run(Target),
    #[command(about = "Show the service's state")]
    Status(Target),
    #[command(about = "Stop the service")]
    Stop(Target),
    #[command(about = "Add the runner if missing, start it and wait until it is online")]
    Up {
        #[arg(value_name = "OWNER/REPO", value_parser = RepoName::parse)]
        repo: Option<RepoName>,
        #[arg(
            long,
            help = "Accept that strangers' pull requests could run code on this machine"
        )]
        allow_public: bool,
        #[arg(
            long,
            value_name = "SECONDS",
            default_value_t = 60,
            help = "How long to wait for the runner to come online"
        )]
        timeout: u64,
        #[arg(long, help = "Print JSON for scripts and agents")]
        json: bool,
    },
    #[command(about = "Download the newest runner app for future runners")]
    Update,
}

#[derive(Debug, Args)]
struct Target {
    #[arg(value_name = "OWNER/REPO", value_parser = RepoName::parse)]
    repo: RepoName,
}

fn main() -> ExitCode {
    match run(&Cli::parse()) {
        Ok(code) => code,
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
        error => {
            let _ = miette::set_hook(Box::new(|_| {
                Box::new(MietteHandlerOpts::new().wrap_lines(false).build())
            }));
            writeln!(stderr, "{:?}", miette::Report::new(error))
        }
    }
}

fn run(cli: &Cli) -> Result<ExitCode, CliError> {
    match &cli.command {
        Command::Add { repo, allow_public } => {
            let platform = platform()?;
            add::run(&runner_home()?, &github()?, platform, repo, *allow_public)?;
        }
        Command::Doctor { json } => doctor::run(&runner_home()?, github(), *json)?,
        Command::List { json } => list::run(&runner_home()?, &github()?, *json)?,
        Command::Remove { repo, local } => {
            require_services()?;
            if *local {
                remove::run_local(&runner_home()?, repo)?;
            } else {
                remove::run(&runner_home()?, &github()?, repo)?;
            }
        }
        Command::Start(target) => {
            platform()?;
            service::start(&runner_home()?, &target.repo)?;
        }
        Command::Run(target) => {
            platform()?;
            match service::run(&runner_home()?, &target.repo)? {}
        }
        Command::Status(target) => {
            platform()?;
            service::status(&runner_home()?, &target.repo)?;
        }
        Command::Stop(target) => {
            platform()?;
            service::stop(&runner_home()?, &target.repo)?;
        }
        Command::Up {
            repo,
            allow_public,
            timeout,
            json,
        } => {
            require_services()?;
            let platform = platform()?;
            let timeout = Duration::from_secs(*timeout);
            let repo = repo.clone().or_else(current_repo).ok_or(CliError::NoRepo)?;
            up::run(
                &runner_home()?,
                &github()?,
                platform,
                &repo,
                *allow_public,
                timeout,
                *json,
            )?;
        }
        Command::Update => {
            let platform = platform()?;
            update::run(&runner_home()?, &github()?, platform)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn platform() -> Result<Platform, CliError> {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Ok(Platform::MacArm64)
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Ok(Platform::MacX64)
    } else {
        let platform = linux_experiment().ok_or(CliError::Unsupported)?;
        if is_root() {
            Err(CliError::Root)
        } else {
            Ok(platform)
        }
    }
}

fn linux_experiment() -> Option<Platform> {
    let platform = if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Platform::LinuxArm64
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Platform::LinuxX64
    } else {
        return None;
    };
    env::var("RUNNERPAD_EXPERIMENTAL")
        .is_ok_and(|names| names.split(',').any(|name| name == "linux"))
        .then_some(platform)
}

fn require_services() -> Result<(), CliError> {
    if cfg!(target_os = "macos") {
        Ok(())
    } else {
        Err(CliError::Unsupported)
    }
}

fn runner_home() -> Result<RunnerHome, CliError> {
    env::var_os("RUNNERPAD_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|home| home.join(".runnerpad")))
        .and_then(|home| path::absolute(home).ok())
        .map(RunnerHome::new)
        .ok_or(CliError::NoHome)
}

fn github() -> Result<GitHubApi, CliError> {
    let url = env::var("GITHUB_API_URL").unwrap_or_else(|_| "https://api.github.com".to_owned());
    let token = runner_adapters::github_token()?;
    Ok(GitHubApi::new(&url, token)?)
}
