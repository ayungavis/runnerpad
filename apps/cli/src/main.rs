mod add;
mod clean;
mod doctor;
mod error;
mod list;
mod output;
mod remove;
mod service;
mod up;
mod update;

use std::{
    env,
    path::{self, PathBuf},
    process::ExitCode,
    time::Duration,
};

use clap::{Args, Parser, Subcommand};
use error::CliError;
use remove::Choice;
use runner::{Platform, RepoName};
use runner_adapters::{GitHubApi, RunnerHome, be_verbose, current_repo, is_root, on_interrupt};

#[derive(Debug, Parser)]
#[command(name = "runnerpad", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    #[arg(
        long,
        short,
        global = true,
        help = "Show every request and everything that GitHub's app prints"
    )]
    verbose: bool,
    #[arg(
        long,
        short,
        global = true,
        conflicts_with = "verbose",
        help = "Only show the result and problems"
    )]
    quiet: bool,
}

#[derive(Debug, Subcommand)]
enum Command {
    #[command(about = "Only register the first runner for a repo")]
    Add {
        #[arg(value_name = "OWNER/REPO", value_parser = RepoName::parse, help = "Repo on GitHub, such as octocat/hello-world")]
        repo: RepoName,
        #[arg(
            long,
            help = "Accept that strangers' pull requests could run code on this machine"
        )]
        allow_public: bool,
    },
    #[command(about = "Delete the checkouts and build files of idle runners")]
    Clean {
        #[arg(value_name = "OWNER/REPO", value_parser = RepoName::parse, help = "Clean only this repo's runners instead of all")]
        repo: Option<RepoName>,
        #[arg(
            long,
            value_name = "NUMBER",
            requires = "repo",
            value_parser = clap::value_parser!(u32).range(1..),
            help = "Choose one runner of a repo that has several"
        )]
        instance: Option<u32>,
        #[arg(long, help = "Only show how much space it would free")]
        dry_run: bool,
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
        #[command(flatten)]
        target: Target,
        #[arg(
            long,
            conflicts_with = "instance",
            help = "Remove every runner of this repo"
        )]
        all: bool,
        #[arg(
            long,
            help = "Skip GitHub, for a repo that is gone or that you cannot reach"
        )]
        local: bool,
    },
    #[command(about = "Install the services of a repo's runners if needed, then start them")]
    Start(Target),
    #[command(about = "Run one runner in this terminal instead of as a service")]
    Run(Target),
    #[command(about = "Show the state of the services of a repo's runners")]
    Status(Target),
    #[command(about = "Stop the services of a repo's runners")]
    Stop(Target),
    #[command(
        about = "Add a runner if there is none, start the repo's runners and wait until they are online"
    )]
    Up {
        #[arg(value_name = "OWNER/REPO", value_parser = RepoName::parse, help = "Repo on GitHub; defaults to the current folder's repo")]
        repo: Option<RepoName>,
        #[arg(
            long,
            help = "Accept that strangers' pull requests could run code on this machine"
        )]
        allow_public: bool,
        #[arg(
            long,
            value_name = "NUMBER",
            value_parser = clap::value_parser!(u8).range(1..=32),
            help = "Have at least this many runners, so jobs can run at the same time"
        )]
        count: Option<u8>,
        #[arg(
            long,
            value_name = "SECONDS",
            default_value_t = 60,
            help = "How long to wait for the runners to come online"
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
    #[arg(value_name = "OWNER/REPO", value_parser = RepoName::parse, help = "Repo on GitHub, such as octocat/hello-world")]
    repo: RepoName,
    #[arg(
        long,
        value_name = "NUMBER",
        value_parser = clap::value_parser!(u32).range(1..),
        help = "Choose one runner of a repo that has several"
    )]
    instance: Option<u32>,
}

fn main() -> ExitCode {
    let cli = Cli::try_parse().unwrap_or_else(|error| {
        if error.use_stderr() && env::args_os().any(|argument| argument == "--json") {
            let _ = output::wrong_usage(&error.to_string());
        }
        error.exit()
    });
    if cli.verbose {
        be_verbose();
    }
    if cli.quiet {
        output::be_quiet();
    }
    if cli.command.changes_runners() {
        let as_json = cli.command.wants_json();
        on_interrupt(move || {
            let _ = output::interrupted(&this_command(), as_json);
        });
    }
    match run(&cli) {
        Ok(code) => code,
        Err(error) => {
            let _ = output::failure(&error, cli.command.wants_json());
            ExitCode::FAILURE
        }
    }
}

fn this_command() -> String {
    let arguments = env::args_os().skip(1);
    let arguments: Vec<_> = arguments
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    format!("runnerpad {}", arguments.join(" "))
}

impl Command {
    fn changes_runners(&self) -> bool {
        !matches!(
            self,
            Self::Doctor { .. } | Self::List { .. } | Self::Run(_) | Self::Status(_)
        )
    }

    fn wants_json(&self) -> bool {
        matches!(
            self,
            Self::Doctor { json: true } | Self::List { json: true } | Self::Up { json: true, .. }
        )
    }
}

fn run(cli: &Cli) -> Result<ExitCode, CliError> {
    match &cli.command {
        Command::Add { repo, allow_public } => {
            let platform = platform()?;
            add::run(&runner_home()?, &github()?, platform, repo, *allow_public)?;
        }
        Command::Clean {
            repo,
            instance,
            dry_run,
        } => {
            platform()?;
            clean::run(
                &runner_home()?,
                &github()?,
                repo.as_ref(),
                *instance,
                *dry_run,
            )?;
        }
        Command::Doctor { json } => doctor::run(&runner_home()?, github(), &platform(), *json)?,
        Command::List { json } => list::run(&runner_home()?, &github()?, *json)?,
        Command::Remove { target, all, local } => {
            platform()?;
            let choice = match target.instance {
                _ if *all => Choice::All,
                Some(instance) => Choice::Instance(instance),
                None => Choice::Only,
            };
            if *local {
                remove::run_local(&runner_home()?, &target.repo, choice)?;
            } else {
                remove::run(&runner_home()?, &github()?, &target.repo, choice)?;
            }
        }
        Command::Start(target) => {
            platform()?;
            service::start(&runner_home()?, &target.repo, target.instance)?;
        }
        Command::Run(target) => {
            platform()?;
            match service::run(&runner_home()?, &target.repo, target.instance)? {}
        }
        Command::Status(target) => {
            platform()?;
            service::status(&runner_home()?, &target.repo, target.instance)?;
        }
        Command::Stop(target) => {
            platform()?;
            service::stop(&runner_home()?, &target.repo, target.instance)?;
        }
        Command::Up {
            repo,
            allow_public,
            count,
            timeout,
            json,
        } => {
            let platform = platform()?;
            let options = up::Options {
                count: count.unwrap_or(1).into(),
                allow_public: *allow_public,
                timeout: Duration::from_secs(*timeout),
                json: *json,
            };
            let repo = repo.clone().or_else(current_repo).ok_or(CliError::NoRepo)?;
            up::run(&runner_home()?, &github()?, platform, &repo, options)?;
        }
        Command::Update => {
            let platform = platform()?;
            update::run(&runner_home()?, &github()?, platform)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn platform() -> Result<Platform, CliError> {
    let platform = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Platform::MacArm64
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Platform::MacX64
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Platform::LinuxArm64
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Platform::LinuxX64
    } else if cfg!(all(windows, target_arch = "aarch64")) {
        Platform::WindowsArm64
    } else if cfg!(all(windows, target_arch = "x86_64")) {
        Platform::WindowsX64
    } else {
        return Err(CliError::Unsupported);
    };
    if cfg!(target_os = "linux") && is_root() {
        Err(CliError::Root)
    } else {
        Ok(platform)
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
