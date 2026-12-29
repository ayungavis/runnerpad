use std::{
    convert::Infallible,
    io::{self, Write},
    process::Command,
    thread,
    time::{Duration, Instant},
};

use runner::{InstalledRunner, RepoName, ServiceState, service_state};
use runner_adapters::{RunnerHome, ServiceError, SystemServices, linger_command};

use crate::error::CliError;

const START_SECONDS: u64 = 2;
const STOP_SECONDS: u64 = 5;

pub fn start(home: &RunnerHome, repo: &RepoName) -> Result<(), CliError> {
    let _lock = home.lock()?;
    start_runner(home, &find(home, repo, 1)?)?;
    keep_after_logout()?;
    writeln!(io::stdout().lock(), "The runner for {repo} is running")?;
    Ok(())
}

pub fn keep_after_logout() -> io::Result<()> {
    if !SystemServices.keep_after_logout() {
        writeln!(
            io::stderr().lock(),
            "warning: the runner stops when you log out. To keep it running and start it \
             with the machine, run: {}",
            linger_command()
        )?;
    }
    Ok(())
}

pub fn start_runner(home: &RunnerHome, runner: &InstalledRunner) -> Result<(), CliError> {
    let state = service_state(runner, &SystemServices);
    if state == ServiceState::Running {
        return Ok(());
    }
    if state == ServiceState::NotInstalled {
        SystemServices.install(runner)?;
    }
    if state == ServiceState::Exited {
        SystemServices.stop(runner)?;
    }
    let runner = find(home, &runner.repo, runner.instance)?;
    SystemServices.start(&runner)?;
    let is_running = || service_state(&runner, &SystemServices) == ServiceState::Running;
    if wait_until(START_SECONDS, is_running) {
        Ok(())
    } else {
        Err(CliError::NotRunning {
            runner: runner.title(),
            logs: runner.folder.join("_diag"),
        })
    }
}

pub fn stop(home: &RunnerHome, repo: &RepoName) -> Result<(), CliError> {
    let _lock = home.lock()?;
    ensure_stopped(&find(home, repo, 1)?)?;
    writeln!(io::stdout().lock(), "The runner for {repo} is stopped")?;
    Ok(())
}

pub fn ensure_stopped(runner: &InstalledRunner) -> Result<(), ServiceError> {
    if !is_loaded(runner) {
        return Ok(());
    }
    SystemServices.stop(runner)?;
    if wait_until(STOP_SECONDS, || !is_loaded(runner)) {
        Ok(())
    } else {
        Err(ServiceError::Failed { action: "stop" })
    }
}

pub fn status(home: &RunnerHome, repo: &RepoName) -> Result<(), CliError> {
    let state = service_state(&find(home, repo, 1)?, &SystemServices);
    writeln!(io::stdout().lock(), "{repo} service: {}", state.as_str())?;
    Ok(())
}

pub fn run(home: &RunnerHome, repo: &RepoName) -> Result<Infallible, CliError> {
    let runner = find(home, repo, 1)?;
    let path = runner.folder.join("run.sh");
    let mut command = Command::new(&path);
    command
        .current_dir(&runner.folder)
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN");
    let source = replace_process(&mut command);
    Err(ServiceError::NoScript { path, source }.into())
}

#[cfg(unix)]
fn replace_process(command: &mut Command) -> io::Error {
    std::os::unix::process::CommandExt::exec(command)
}

#[cfg(not(unix))]
fn replace_process(_command: &mut Command) -> io::Error {
    io::ErrorKind::Unsupported.into()
}

fn is_loaded(runner: &InstalledRunner) -> bool {
    !matches!(
        service_state(runner, &SystemServices),
        ServiceState::NotInstalled | ServiceState::Stopped
    )
}

fn wait_until(seconds: u64, is_done: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while !is_done() {
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(100));
    }
    true
}

pub fn find(
    home: &RunnerHome,
    repo: &RepoName,
    instance: u32,
) -> Result<InstalledRunner, CliError> {
    home.find_all(repo)?
        .into_iter()
        .find(|runner| runner.instance == instance)
        .ok_or_else(|| CliError::NoRunner(repo.clone()))
}
