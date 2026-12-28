use std::io::{self, Write};

use runner::Platform;
use runner_adapters::{GitHubApi, RunnerHome};

use crate::error::CliError;

pub fn run(home: &RunnerHome, github: &GitHubApi, platform: Platform) -> Result<(), CliError> {
    let _lock = home.lock()?;
    let release = github.latest_app(platform)?;
    if !home.has_app(&release) {
        writeln!(
            io::stderr().lock(),
            "Downloading GitHub's runner app {}",
            release.version
        )?;
    }
    home.install_app(github, &release)?;
    writeln!(
        io::stdout().lock(),
        "Runner app {} is ready. New runners use it; existing ones update themselves.",
        release.version
    )?;
    Ok(())
}
