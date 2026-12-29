use std::io::{self, Write};

use runner::{GitHubStatus, InstalledRunner, RepoName, inspect};
use runner_adapters::{GitHubApi, RunnerHome, SystemServices};
use secrecy::SecretString;

use crate::{error::CliError, service};

pub fn run(home: &RunnerHome, github: &GitHubApi, repo: &RepoName) -> Result<(), CliError> {
    let _lock = home.lock()?;
    let runner = service::find(home, repo, 1)?;
    let token = removal_token(github, &runner)?;
    uninstall(&runner)?;
    if let Some(token) = token {
        home.unregister(&runner, &token)?;
    }
    delete(home, &runner)
}

pub fn run_local(home: &RunnerHome, repo: &RepoName) -> Result<(), CliError> {
    let _lock = home.lock()?;
    let runner = service::find(home, repo, 1)?;
    writeln!(
        io::stderr().lock(),
        "GitHub may still list this runner, and any job it is running will be cut off"
    )?;
    uninstall(&runner)?;
    delete(home, &runner)
}

fn removal_token(
    github: &GitHubApi,
    runner: &InstalledRunner,
) -> Result<Option<SecretString>, CliError> {
    let repo = &runner.repo;
    let refused = |source| CliError::RemovalRefused {
        repo: repo.clone(),
        source,
    };
    let report = inspect(runner.clone(), github, &SystemServices);
    if let Some(error) = report.error {
        return Err(refused(error));
    }
    if report.busy == Some(true) {
        return Err(CliError::Busy(repo.clone()));
    }
    match report.status {
        GitHubStatus::Online | GitHubStatus::Offline => {
            github.removal_token(repo).map(Some).map_err(refused)
        }
        _ => Ok(None),
    }
}

fn uninstall(runner: &InstalledRunner) -> Result<(), CliError> {
    service::ensure_stopped(runner)?;
    if runner.service.is_some() {
        SystemServices.uninstall(runner)?;
    }
    Ok(())
}

fn delete(home: &RunnerHome, runner: &InstalledRunner) -> Result<(), CliError> {
    home.delete(runner)?;
    writeln!(
        io::stdout().lock(),
        "Removed the runner for {}",
        runner.repo
    )?;
    Ok(())
}
