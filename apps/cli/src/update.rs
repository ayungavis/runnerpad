use runner::Platform;
use runner_adapters::{GitHubApi, RunnerHome};

use crate::{error::CliError, output};

pub fn run(home: &RunnerHome, github: &GitHubApi, platform: Platform) -> Result<(), CliError> {
    let _lock = home.lock()?;
    let version = install(home, github, platform)?;
    output::result(format_args!(
        "Runner app {version} is ready. New runners use it; existing ones update themselves."
    ))?;
    Ok(())
}

pub fn install(
    home: &RunnerHome,
    github: &GitHubApi,
    platform: Platform,
) -> Result<String, CliError> {
    let release = github.latest_app(platform)?;
    if !home.has_app(&release) {
        output::message(format_args!(
            "Downloading GitHub's runner app {}",
            release.version
        ))?;
    }
    home.install_app(github, &release)?;
    Ok(release.version)
}
