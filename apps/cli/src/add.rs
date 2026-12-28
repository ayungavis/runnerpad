use std::io::{self, Write};

use runner::{GitHub, Platform, RepoName};
use runner_adapters::{GitHubApi, RunnerHome};

use crate::{error::CliError, update};

pub fn run(
    home: &RunnerHome,
    github: &GitHubApi,
    platform: Platform,
    repo: &RepoName,
    allow_public: bool,
) -> Result<(), CliError> {
    let _lock = home.lock()?;
    home.check_unused(repo)?;
    if !github.is_private(repo)? && !allow_public {
        return Err(CliError::PublicRepo(repo.clone()));
    }
    if !home.has_current_app() {
        update::install(home, github, platform)?;
    }
    let token = github.registration_token(repo)?;
    home.register(repo, &token)?;
    let mut stdout = io::stdout().lock();
    writeln!(
        stdout,
        "Registered. In {repo}'s workflow use:  runs-on: [self-hosted, macOS, {}]",
        repo.label()
    )?;
    writeln!(stdout, "Then start it:  runnerpad start {repo}")?;
    Ok(())
}
