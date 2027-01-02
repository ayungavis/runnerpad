use std::{
    convert::Infallible,
    io,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use runner::{GitHub, InstalledRunner, RepoName, ServiceState, inspect, service_state};
use runner_adapters::{
    RunnerHome, ServiceError, SystemServices, is_systemd_reachable, linger_command,
};
use serde::Serialize;

use crate::{
    error::CliError,
    list::service_tone,
    output::{self, toned},
};

const START_SECONDS: u64 = 2;
const STOP_SECONDS: u64 = 5;

#[derive(Serialize)]
struct Report {
    repo: String,
    runners: Vec<Row>,
}

#[derive(Serialize)]
struct Row {
    instance: u32,
    name: String,
    service: ServiceState,
}

fn report(home: &RunnerHome, repo: &RepoName, instance: Option<u32>) -> Result<(), CliError> {
    let runners = find_all(home, repo, instance)?;
    let repo = runners[0].repo.to_string();
    let runners = runners
        .into_iter()
        .map(|runner| Row {
            instance: runner.instance,
            service: service_state(&runner, &SystemServices),
            name: runner.agent_name.unwrap_or_default(),
        })
        .collect();
    Ok(output::json(&Report { repo, runners })?)
}

pub fn start(
    home: &RunnerHome,
    repo: &RepoName,
    instance: Option<u32>,
    json: bool,
) -> Result<(), CliError> {
    let _lock = home.lock()?;
    for runner in find_all(home, repo, instance)? {
        start_runner(home, &runner)?;
        if json {
            continue;
        }
        output::result(format_args!("The runner for {} is running", runner.title()))?;
    }
    if json {
        report(home, repo, instance)?;
    }
    Ok(keep_after_logout()?)
}

pub fn keep_after_logout() -> io::Result<()> {
    if !SystemServices.keep_after_logout() {
        output::warning(format_args!(
            "the runner stops when you log out. To keep it running and start it \
             with the machine, run: {}",
            linger_command()
        ))?;
    }
    Ok(())
}

pub fn check_manager() -> Result<(), ServiceError> {
    if cfg!(target_os = "linux") && !is_systemd_reachable() {
        Err(ServiceError::NoSystemd)
    } else {
        Ok(())
    }
}

pub fn label(runner: &InstalledRunner, runners: usize) -> String {
    if runners > 1 {
        format!(" (#{})", runner.instance)
    } else {
        String::new()
    }
}

pub fn start_with_progress(
    home: &RunnerHome,
    runner: &InstalledRunner,
    label: &str,
) -> Result<(), CliError> {
    let done = match service_state(runner, &SystemServices) {
        ServiceState::Running => return Ok(()),
        ServiceState::NotInstalled => "Service installed and started",
        _ => "Service started",
    };
    output::begin("Starting the service")?;
    start_runner(home, runner)?;
    Ok(output::done(format_args!("{done}{label}"))?)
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
            output::warning(format_args!(
                "{} does not restart by itself yet, because it may be running a job; \
                 when it is idle, run: runnerpad up {}",
                runner.title(),
                runner.repo
            ))?;
            return Ok(());
        }
        ensure_stopped(runner)?;
    }
    SystemServices.restart_automatically(runner)?;
    Ok(output::done(format_args!(
        "{} now restarts by itself",
        runner.title()
    ))?)
}

pub fn stop(
    home: &RunnerHome,
    repo: &RepoName,
    instance: Option<u32>,
    json: bool,
) -> Result<(), CliError> {
    let _lock = home.lock()?;
    for runner in find_all(home, repo, instance)? {
        ensure_stopped(&runner)?;
        if json {
            continue;
        }
        output::result(format_args!("The runner for {} is stopped", runner.title()))?;
    }
    if json {
        report(home, repo, instance)?;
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
        Err(ServiceError::Failed {
            action: "stop",
            output: String::new(),
        })
    }
}

pub fn status(
    home: &RunnerHome,
    repo: &RepoName,
    instance: Option<u32>,
    json: bool,
) -> Result<(), CliError> {
    if json {
        return report(home, repo, instance);
    }
    for runner in find_all(home, repo, instance)? {
        let state = service_state(&runner, &SystemServices);
        output::result(format_args!(
            "{} service: {}",
            runner.title(),
            toned(state.as_str(), service_tone(state))
        ))?;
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
    runner_adapters::ignore_interrupts();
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
