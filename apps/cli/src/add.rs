use std::io::{self, Write};

use runner::{GitHub, Platform, RepoName};
use runner_adapters::{GitHubApi, RunnerHome, is_root};

use crate::{error::CliError, update};

pub fn run(
    home: &RunnerHome,
    github: &GitHubApi,
    platform: Platform,
    repo: &RepoName,
    allow_public: bool,
) -> Result<(), CliError> {
    if is_root() {
        return Err(CliError::Root);
    }
    let _lock = home.lock()?;
    home.check_unused(repo)?;
    check_visibility(github, repo, allow_public)?;
    register(home, github, platform, repo)?;
    let mut stdout = io::stdout().lock();
    writeln!(
        stdout,
        "Registered. In {repo}'s workflow use:  runs-on: [{}]",
        runs_on(platform, repo).join(", ")
    )?;
    writeln!(stdout, "Then start it:  runnerpad start {repo}")?;
    Ok(())
}

pub fn check_visibility(
    github: &impl GitHub,
    repo: &RepoName,
    allow_public: bool,
) -> Result<(), CliError> {
    if github.is_private(repo)? || allow_public {
        Ok(())
    } else {
        Err(CliError::PublicRepo(repo.clone()))
    }
}

pub fn register(
    home: &RunnerHome,
    github: &GitHubApi,
    platform: Platform,
    repo: &RepoName,
) -> Result<(), CliError> {
    if !home.has_current_app() {
        update::install(home, github, platform)?;
    }
    let token = github.registration_token(repo)?;
    Ok(home.register(repo, &token)?)
}

pub fn runs_on(platform: Platform, repo: &RepoName) -> [String; 3] {
    [
        "self-hosted".to_owned(),
        platform.label().to_owned(),
        repo.label(),
    ]
}
