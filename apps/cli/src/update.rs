use runner::Platform;
use runner_adapters::{GitHubApi, RunnerHome};
use serde::Serialize;

use crate::{error::CliError, output};

#[derive(Serialize)]
struct Updated {
    version: String,
}

pub fn run(
    home: &RunnerHome,
    github: &GitHubApi,
    platform: Platform,
    json: bool,
) -> Result<(), CliError> {
    let _lock = home.lock()?;
    let version = install(home, github, platform)?;
    if json {
        return Ok(output::json(&Updated { version })?);
    }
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
    if home.has_app(&release) {
        home.install_app(github, &release, &|_| ())?;
    } else {
        let app = format!("GitHub's runner app {}", release.version);
        output::begin_slow(format_args!("Downloading {app}"))?;
        home.install_app(github, &release, &|percent| {
            let _ = if percent < 100 {
                output::update(format_args!("Downloading {app}: {percent}%"))
            } else {
                output::update(format_args!("Checking and unpacking {app}"))
            };
        })?;
        output::done(format_args!("Downloaded {app}"))?;
    }
    Ok(release.version)
}
