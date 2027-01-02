use runner::{GitHub, InstalledRunner, Platform, RepoName};
use runner_adapters::{GitHubApi, RunnerHome};
use secrecy::SecretString;
use serde::Serialize;

use crate::{error::CliError, output, service, update};

#[derive(Serialize)]
struct Registered {
    repo: String,
    runs_on: [String; 3],
    runners: Vec<Named>,
}

#[derive(Serialize)]
pub struct Named {
    instance: u32,
    name: String,
}

impl From<&InstalledRunner> for Named {
    fn from(runner: &InstalledRunner) -> Self {
        Self {
            instance: runner.instance,
            name: runner.agent_name.clone().unwrap_or_default(),
        }
    }
}

pub fn run(
    home: &RunnerHome,
    github: &GitHubApi,
    platform: Platform,
    repo: &RepoName,
    allow_public: bool,
    json: bool,
) -> Result<(), CliError> {
    let _lock = home.lock()?;
    home.check_unused(repo, 1)?;
    check_visibility(github, repo, allow_public)?;
    let token = prepare(home, github, platform, repo)?;
    register(home, repo, 1, &token, "")?;
    if json {
        return Ok(output::json(&Registered {
            repo: repo.to_string(),
            runs_on: runs_on(platform, repo),
            runners: vec![(&service::find_one(home, repo, Some(1), "")?).into()],
        })?);
    }
    output::result(format_args!(
        "Registered. In {repo}'s workflow use:\n  runs-on: [{}]\nThen start it with: runnerpad start {repo}",
        runs_on(platform, repo).join(", ")
    ))?;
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

pub fn prepare(
    home: &RunnerHome,
    github: &GitHubApi,
    platform: Platform,
    repo: &RepoName,
) -> Result<SecretString, CliError> {
    let token = github.registration_token(repo)?;
    output::done("Access to the repo")?;
    if !home.has_current_app() {
        update::install(home, github, platform)?;
    }
    output::done("GitHub's runner app is ready")?;
    Ok(token)
}

pub fn register(
    home: &RunnerHome,
    repo: &RepoName,
    instance: u32,
    token: &SecretString,
    label: &str,
) -> Result<(), CliError> {
    output::begin("Registering on GitHub")?;
    home.register(repo, instance, token)?;
    Ok(output::done(format_args!("Registered on GitHub{label}"))?)
}

pub fn runs_on(platform: Platform, repo: &RepoName) -> [String; 3] {
    [
        "self-hosted".to_owned(),
        platform.label().to_owned(),
        repo.label(),
    ]
}
