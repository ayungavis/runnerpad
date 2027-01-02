use runner::{
    Check, Fix, GitHub, Level, OncePerRepo, Platform, check_libraries, check_restart, check_runner,
    check_sleep, check_space, check_visibility, check_windows_sleep, inspect,
};
use runner_adapters::{
    GitHubApi, RunnerHome, ServiceError, SystemServices, available_space, is_lingering,
    is_systemd_reachable, linger_command, power_settings, shared_libraries,
};
use serde::Serialize;

use crate::{
    error::{CliError, ROOT_HELP, SYSTEMD_HELP, login_fix},
    output::{self, Tone, toned},
};

#[derive(Serialize)]
struct Diagnosis {
    ok: bool,
    checks: Vec<Check>,
}

pub fn run(
    home: &RunnerHome,
    github: Result<GitHubApi, CliError>,
    platform: &Result<Platform, CliError>,
    json: bool,
) -> Result<(), CliError> {
    let mut checks = vec![check_platform(platform), check_disk(home)];
    match platform {
        Ok(Platform::LinuxArm64 | Platform::LinuxX64) => checks.extend(check_linux(home)?),
        Ok(Platform::MacArm64 | Platform::MacX64) => checks.extend(check_power(home, check_sleep)?),
        Ok(Platform::WindowsArm64 | Platform::WindowsX64) => {
            checks.extend(check_power(home, check_windows_sleep)?);
        }
        Err(_) => {}
    }
    match github {
        Ok(github) => {
            checks.push(Check::ok("GitHub login found"));
            checks.extend(check_runners(home, &github)?);
        }
        Err(CliError::Login(error)) => {
            checks.push(Check::fail(error.to_string(), login_fix(&error)));
        }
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

fn check_platform(platform: &Result<Platform, CliError>) -> Check {
    match platform {
        Ok(Platform::MacArm64 | Platform::MacX64) => Check::ok("supported Mac"),
        Ok(Platform::LinuxArm64 | Platform::LinuxX64) => Check::ok("supported Linux system"),
        Ok(Platform::WindowsArm64 | Platform::WindowsX64) => Check::ok("supported Windows PC"),
        Err(CliError::Root) => Check::fail(CliError::Root.to_string(), ROOT_HELP),
        Err(_) => Check::fail(
            "this system is not supported",
            "use a Mac, Linux or Windows on an x64 or ARM64 processor",
        ),
    }
}

fn check_power(
    home: &RunnerHome,
    check: fn(&str) -> Option<Check>,
) -> Result<Option<Check>, CliError> {
    if home.installed()?.is_empty() {
        return Ok(None);
    }
    Ok(power_settings().and_then(|settings| check(&settings)))
}

fn check_linux(home: &RunnerHome) -> Result<Vec<Check>, CliError> {
    let mut checks = Vec::new();
    if let Some(installed) = shared_libraries() {
        checks.push(check_libraries(&installed, &home.library_script()));
    }
    if !is_systemd_reachable() {
        checks.push(Check::fail(
            ServiceError::NoSystemd.to_string(),
            SYSTEMD_HELP,
        ));
        return Ok(checks);
    }
    checks.push(Check::ok("systemd is available"));
    if !is_lingering() && !home.installed()?.is_empty() {
        checks.push(Check::warn(
            "runners stop when you log out",
            Fix::run(linger_command()).after_asking(),
        ));
    }
    Ok(checks)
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
    let github = OncePerRepo::new(github);
    let mut checks = Vec::new();
    let mut previous = None;
    for runner in home.installed()? {
        let repo = runner.repo.clone();
        if previous.as_ref() != Some(&repo)
            && let Ok(is_private) = github.is_private(&repo)
        {
            checks.extend(check_visibility(&repo, is_private));
        }
        let report = inspect(runner, &github, &SystemServices);
        checks.push(check_runner(&report));
        let never_restarts = SystemServices.never_restarts(&report.runner);
        checks.extend(check_restart(&report, never_restarts));
        previous = Some(repo);
    }
    if checks.is_empty() {
        checks.push(Check::ok(
            "no runners yet; add one with: runnerpad up OWNER/REPO",
        ));
    }
    Ok(checks)
}

fn print(checks: Vec<Check>, ok: bool, json: bool) -> std::io::Result<()> {
    if json {
        return output::json(&Diagnosis { ok, checks });
    }
    for check in checks {
        let level = match check.level {
            Level::Ok => toned("ok", Tone::Good) + "   ",
            Level::Warn => toned("warn", Tone::Caution) + " ",
            Level::Fail => toned("FAIL", Tone::Bad) + " ",
        };
        output::result(format_args!("{level} {}", check.message))?;
        if let Some(fix) = check.fix {
            output::result(format_args!("      fix: {fix}"))?;
        }
    }
    Ok(())
}
