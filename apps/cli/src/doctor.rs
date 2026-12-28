use std::io::{self, Write};

use runner::{Check, GitHub, Level, check_runner, check_space, check_visibility, inspect};
use runner_adapters::{GitHubApi, RunnerHome, SystemServices, available_space};
use serde::Serialize;

use crate::error::{CliError, LOGIN_HELP};

#[derive(Serialize)]
struct Diagnosis {
    ok: bool,
    checks: Vec<Check>,
}

pub fn run(
    home: &RunnerHome,
    github: Result<GitHubApi, CliError>,
    json: bool,
) -> Result<(), CliError> {
    let mut checks = vec![check_platform(), check_disk(home)];
    match github {
        Ok(github) => {
            checks.push(Check::ok("GitHub login found"));
            checks.extend(check_runners(home, &github)?);
        }
        Err(CliError::Login(error)) => checks.push(Check::fail(error.to_string(), LOGIN_HELP)),
        Err(error) => return Err(error),
    }
    let problems = checks
        .iter()
        .filter(|check| check.level == Level::Fail)
        .count();
    print(checks, problems == 0, json)?;
    if problems == 0 {
        Ok(())
    } else {
        Err(CliError::ProblemsFound(problems))
    }
}

fn check_platform() -> Check {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Check::ok("Apple Silicon Mac")
    } else {
        Check::fail(
            "this is not an Apple Silicon Mac",
            "use an Apple Silicon Mac; other systems are not supported yet",
        )
    }
}

fn check_disk(home: &RunnerHome) -> Check {
    match available_space(home.path()) {
        Ok(bytes) => check_space(bytes),
        Err(error) => Check::warn(
            format!("could not measure free disk space: {error}"),
            "check that you can read RUNNERPAD_HOME",
        ),
    }
}

fn check_runners(home: &RunnerHome, github: &impl GitHub) -> Result<Vec<Check>, CliError> {
    let mut checks = Vec::new();
    for runner in home.installed()? {
        let report = inspect(runner, github, &SystemServices);
        if let Ok(is_private) = github.is_private(&report.runner.repo) {
            checks.extend(check_visibility(&report, is_private));
        }
        checks.push(check_runner(&report));
    }
    if checks.is_empty() {
        checks.push(Check::ok(
            "no runners yet; add one with: runnerpad up OWNER/REPO",
        ));
    }
    Ok(checks)
}

fn print(checks: Vec<Check>, ok: bool, json: bool) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    if json {
        serde_json::to_writer(&mut stdout, &Diagnosis { ok, checks })?;
        return writeln!(stdout);
    }
    for check in checks {
        let level = match check.level {
            Level::Ok => "ok",
            Level::Warn => "warn",
            Level::Fail => "FAIL",
        };
        writeln!(stdout, "{level:<5} {}", check.message)?;
        if let Some(fix) = check.fix {
            writeln!(stdout, "      fix: {fix}")?;
        }
    }
    Ok(())
}
