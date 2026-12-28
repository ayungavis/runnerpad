use std::{
    io::{self, Write},
    thread,
    time::{Duration, Instant},
};

use runner::{GitHub, GitHubError, GitHubStatus, InstalledRunner, Platform, RepoName, inspect};
use runner_adapters::{GitHubApi, RunnerHome, SystemServices};
use serde::Serialize;

use crate::{add, error::CliError, service};

#[derive(Serialize)]
struct Ready {
    repo: String,
    status: GitHubStatus,
    runs_on: [String; 3],
}

pub fn run(
    home: &RunnerHome,
    github: &GitHubApi,
    platform: Platform,
    repo: &RepoName,
    allow_public: bool,
    timeout: Duration,
    json: bool,
) -> Result<(), CliError> {
    writeln!(io::stderr().lock(), "Setting up the runner for {repo}")?;
    let lock = home.lock()?;
    add::check_visibility(github, repo, allow_public)?;
    match home
        .find(repo)?
        .filter(|runner| runner.agent_name.is_some())
    {
        None => add::register(home, github, platform, repo)?,
        Some(runner) => {
            if read_status(runner, github)? == GitHubStatus::NotRegistered {
                return Err(CliError::LostRegistration(repo.clone()));
            }
        }
    }
    service::ensure_running(home, repo)?;
    drop(lock);
    writeln!(
        io::stderr().lock(),
        "Waiting for GitHub to see {repo} online"
    )?;
    wait_until_online(&service::find(home, repo)?, github, timeout)?;
    print_ready(platform, repo, json)?;
    Ok(())
}

fn print_ready(platform: Platform, repo: &RepoName, json: bool) -> io::Result<()> {
    let runs_on = add::runs_on(platform, repo);
    let mut stdout = io::stdout().lock();
    if json {
        let ready = Ready {
            repo: repo.to_string(),
            status: GitHubStatus::Online,
            runs_on,
        };
        serde_json::to_writer(&mut stdout, &ready)?;
        writeln!(stdout)
    } else {
        let runs_on = runs_on.join(", ");
        writeln!(
            stdout,
            "Online. In {repo}'s workflow use:  runs-on: [{runs_on}]"
        )
    }
}

fn wait_until_online(
    runner: &InstalledRunner,
    github: &impl GitHub,
    timeout: Duration,
) -> Result<(), CliError> {
    let deadline = Instant::now() + timeout;
    loop {
        if read_status(runner.clone(), github)? == GitHubStatus::Online {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(CliError::NotOnline {
                repo: runner.repo.clone(),
                logs: runner.folder.join("_diag"),
            });
        }
        thread::sleep(Duration::from_secs(1));
    }
}

fn read_status(runner: InstalledRunner, github: &impl GitHub) -> Result<GitHubStatus, CliError> {
    let report = inspect(runner, github, &SystemServices);
    match report.error {
        Some(error @ (GitHubError::Unauthorized | GitHubError::NoAccess)) => Err(error.into()),
        _ => Ok(report.status),
    }
}
