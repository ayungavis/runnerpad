use runner::{GitHubError, GitHubStatus, InstalledRunner, OncePerRepo, RepoName, inspect};
use runner_adapters::{GitHubApi, RunnerHome, SystemServices};
use serde::Serialize;

use crate::{
    add::Named,
    error::CliError,
    output,
    service::{self, find_all, find_one},
};

#[derive(Serialize)]
struct Removal {
    repo: String,
    removed: Vec<Named>,
}

#[derive(Debug, Clone, Copy)]
pub enum Choice {
    Only,
    Instance(u32),
    All,
}

pub fn run(
    home: &RunnerHome,
    github: &GitHubApi,
    repo: &RepoName,
    choice: Choice,
    json: bool,
) -> Result<(), CliError> {
    let _lock = home.lock()?;
    let runners = choose(home, repo, choice)?;
    let registered = registered_and_idle(github, &runners, choice)?;
    let token = if registered.contains(&true) {
        Some(
            github
                .removal_token(&runners[0].repo)
                .map_err(|source| refused(&runners[0], choice, source))?,
        )
    } else {
        None
    };
    output::message(format_args!("Removing the runner for {repo}"))?;
    uninstall(&runners)?;
    for (runner, is_registered) in runners.iter().zip(registered) {
        if let Some(token) = token.as_ref().filter(|_| is_registered) {
            output::begin("Unregistering on GitHub")?;
            home.unregister(runner, token)?;
            output::done(format_args!(
                "Unregistered on GitHub{}",
                service::label(runner, runners.len())
            ))?;
        }
        delete(home, runner, json)?;
    }
    report(&runners, json)
}

pub fn run_local(
    home: &RunnerHome,
    repo: &RepoName,
    choice: Choice,
    json: bool,
) -> Result<(), CliError> {
    let _lock = home.lock()?;
    let runners = choose(home, repo, choice)?;
    output::warning(
        "GitHub may still list this runner, and any job it is running will be cut off",
    )?;
    uninstall(&runners)?;
    for runner in &runners {
        delete(home, runner, json)?;
    }
    report(&runners, json)
}

fn report(runners: &[InstalledRunner], json: bool) -> Result<(), CliError> {
    if json {
        output::json(&Removal {
            repo: runners[0].repo.to_string(),
            removed: runners.iter().map(Named::from).collect(),
        })?;
    }
    Ok(())
}

fn choose(
    home: &RunnerHome,
    repo: &RepoName,
    choice: Choice,
) -> Result<Vec<InstalledRunner>, CliError> {
    match choice {
        Choice::All => find_all(home, repo, None),
        Choice::Instance(instance) => find_all(home, repo, Some(instance)),
        Choice::Only => {
            find_one(home, repo, None, ", or remove all with --all").map(|runner| vec![runner])
        }
    }
}

fn registered_and_idle(
    github: &GitHubApi,
    runners: &[InstalledRunner],
    choice: Choice,
) -> Result<Vec<bool>, CliError> {
    let github = OncePerRepo::new(github);
    let mut registered = Vec::new();
    for runner in runners {
        let report = inspect(runner.clone(), &github, &SystemServices);
        if let Some(error) = report.error {
            return Err(refused(runner, choice, error));
        }
        if report.busy == Some(true) {
            return Err(CliError::Busy(runner.title()));
        }
        registered.push(matches!(
            report.status,
            GitHubStatus::Online | GitHubStatus::Offline
        ));
    }
    Ok(registered)
}

fn refused(runner: &InstalledRunner, choice: Choice, source: GitHubError) -> CliError {
    if source != GitHubError::NoAccess {
        return source.into();
    }
    let arguments = match choice {
        Choice::All => format!("{} --all", runner.repo),
        Choice::Only | Choice::Instance(_) => runner.arguments(),
    };
    CliError::RemovalRefused {
        repo: runner.repo.clone(),
        arguments,
        source,
    }
}

fn uninstall(runners: &[InstalledRunner]) -> Result<(), CliError> {
    for runner in runners {
        if runner.service.is_none() {
            continue;
        }
        output::begin("Stopping the service")?;
        service::ensure_stopped(runner)?;
        SystemServices.uninstall(runner)?;
        output::done(format_args!(
            "Service stopped and removed{}",
            service::label(runner, runners.len())
        ))?;
    }
    Ok(())
}

fn delete(home: &RunnerHome, runner: &InstalledRunner, json: bool) -> Result<(), CliError> {
    home.delete(runner)?;
    if json {
        return Ok(());
    }
    output::result(format_args!("Removed the runner for {}", runner.title()))?;
    Ok(())
}
