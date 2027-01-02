use std::{
    convert::Infallible,
    io::{self, Write},
    process::Command,
    thread,
    time::{Duration, Instant},
};

use runner::{GitHub, InstalledRunner, RepoName, ServiceState, inspect, service_state};
use runner_adapters::{RunnerHome, ServiceError, SystemServices, linger_command};

use crate::error::CliError;

const START_SECONDS: u64 = 2;
const STOP_SECONDS: u64 = 5;

pub fn start(home: &RunnerHome, repo: &RepoName, instance: Option<u32>) -> Result<(), CliError> {
    let _lock = home.lock()?;
    for runner in find_all(home, repo, instance)? {
        start_runner(home, &runner)?;
        writeln!(
            io::stdout().lock(),
            "The runner for {} is running",
            runner.title()
        )?;
    }
    Ok(keep_after_logout()?)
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
    let runner = find_one(home, &runner.repo, Some(runner.instance), "")?;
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

pub fn update(runner: &InstalledRunner, github: &impl GitHub) -> Result<(), CliError> {
    let state = service_state(runner, &SystemServices);
    if state == ServiceState::NotInstalled || !SystemServices.never_restarts(runner) {
        return Ok(());
    }
    if cfg!(target_os = "macos") && state == ServiceState::Running {
        let is_idle = inspect(runner.clone(), github, &SystemServices).busy == Some(false);
        if !is_idle {
            writeln!(
                io::stderr().lock(),
                "warning: {} does not restart by itself yet, because it may be running a job; \
                 when it is idle, run: runnerpad up {}",
                runner.title(),
                runner.repo
            )?;
            return Ok(());
        }
        ensure_stopped(runner)?;
    }
    Ok(SystemServices.restart_automatically(runner)?)
}

pub fn stop(home: &RunnerHome, repo: &RepoName, instance: Option<u32>) -> Result<(), CliError> {
    let _lock = home.lock()?;
    for runner in find_all(home, repo, instance)? {
        ensure_stopped(&runner)?;
        writeln!(
            io::stdout().lock(),
            "The runner for {} is stopped",
            runner.title()
        )?;
    }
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

pub fn status(home: &RunnerHome, repo: &RepoName, instance: Option<u32>) -> Result<(), CliError> {
    for runner in find_all(home, repo, instance)? {
        let state = service_state(&runner, &SystemServices);
        writeln!(
            io::stdout().lock(),
            "{} service: {}",
            runner.title(),
            state.as_str()
        )?;
    }
    Ok(())
}

pub fn run(
    home: &RunnerHome,
    repo: &RepoName,
    instance: Option<u32>,
) -> Result<Infallible, CliError> {
    let runner = find_one(home, repo, instance, "")?;
    let path = runner
        .folder
        .join(if cfg!(windows) { "run.cmd" } else { "run.sh" });
    let mut command = Command::new(&path);
    command
        .current_dir(&runner.folder)
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN");
    if cfg!(windows) {
        command.env("PSExecutionPolicyPreference", "RemoteSigned");
    }
    let source = replace_process(&mut command);
    Err(ServiceError::NoScript { path, source }.into())
}

#[cfg(unix)]
fn replace_process(command: &mut Command) -> io::Error {
    std::os::unix::process::CommandExt::exec(command)
}

#[cfg(not(unix))]
fn replace_process(command: &mut Command) -> io::Error {
    if let Err(error) = std::fs::metadata(command.get_program()) {
        return error;
    }
    let _ = ctrlc::set_handler(|| ());
    match command.status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => error,
    }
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

pub fn find_all(
    home: &RunnerHome,
    repo: &RepoName,
    instance: Option<u32>,
) -> Result<Vec<InstalledRunner>, CliError> {
    let mut runners = home.find_all(repo)?;
    runners.retain(|runner| instance.is_none_or(|instance| runner.instance == instance));
    if runners.is_empty() {
        Err(CliError::NoRunner {
            repo: repo.clone(),
            instance,
        })
    } else {
        Ok(runners)
    }
}

pub fn find_one(
    home: &RunnerHome,
    repo: &RepoName,
    instance: Option<u32>,
    other_choice: &'static str,
) -> Result<InstalledRunner, CliError> {
    let mut runners = find_all(home, repo, instance)?;
    if runners.len() > 1 {
        let instances: Vec<_> = runners
            .iter()
            .map(|runner| runner.instance.to_string())
            .collect();
        return Err(CliError::SeveralRunners {
            repo: repo.clone(),
            count: runners.len(),
            instances: instances.join(", "),
            other_choice,
        });
    }
    Ok(runners.remove(0))
}
