use std::{
    fs, io,
    path::Path,
    process::{Command, Stdio},
};

use runner::{InstalledRunner, ServiceState};

use crate::{ServiceError, registration::remove_file, service::service_name};

const PROGRAM: &str = "powershell.exe";
const CONNECT: &str = include_str!("task/connect.ps1");
const STATE: &str = include_str!("task/state.ps1");
const INSTALL: &str = include_str!("task/install.ps1");
const START: &str = include_str!("task/start.ps1");
const UNINSTALL: &str = include_str!("task/uninstall.ps1");
const STOP: &str = include_str!("task/stop.ps1");

pub fn state(task: &str) -> ServiceState {
    let output = powershell(STATE).env("RUNNERPAD_TASK", task).output();
    let Some(output) = output.ok().filter(|output| output.status.success()) else {
        return ServiceState::Unknown;
    };
    match String::from_utf8_lossy(&output.stdout).trim() {
        "0" => ServiceState::NotInstalled,
        "1" => ServiceState::Stopped,
        "2" | "4" => ServiceState::Running,
        "3" => ServiceState::Exited,
        _ => ServiceState::Unknown,
    }
}

pub fn install(runner: &InstalledRunner) -> Result<(), ServiceError> {
    let task = service_name(runner).ok_or(ServiceError::NotRegistered)?;
    let folder = full_path(&runner.folder).map_err(|source| ServiceError::NoFile { source })?;
    let mut command = powershell(INSTALL);
    command.env("RUNNERPAD_TASK", &task).env(
        "RUNNERPAD_XML",
        definition(&runner.repo.to_string(), &folder),
    );
    run("install", command)?;
    fs::write(runner.folder.join(".service"), format!("{task}\n"))
        .map_err(|source| ServiceError::NoFile { source })
}

pub fn start(runner: &InstalledRunner) -> Result<(), ServiceError> {
    control("start", START, runner)
}

pub fn stop(runner: &InstalledRunner) -> Result<(), ServiceError> {
    control("stop", STOP, runner)
}

pub fn uninstall(runner: &InstalledRunner) -> Result<(), ServiceError> {
    control("uninstall", UNINSTALL, runner)?;
    remove_file(&runner.folder.join(".service")).map_err(|source| ServiceError::NoFile { source })
}

fn control(
    action: &'static str,
    script: &str,
    runner: &InstalledRunner,
) -> Result<(), ServiceError> {
    let task = runner
        .service
        .as_deref()
        .ok_or(ServiceError::NotRegistered)?;
    let folder = full_path(&runner.folder).map_err(|source| ServiceError::NoFile { source })?;
    let mut command = powershell(script);
    command
        .env("RUNNERPAD_TASK", task)
        .env("RUNNERPAD_FOLDER", folder);
    run(action, command)
}

fn powershell(script: &str) -> Command {
    let mut command = Command::new(PROGRAM);
    command
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!("{CONNECT}\n{script}\nexit 0"))
        .stdin(Stdio::null());
    command
}

fn run(action: &'static str, mut command: Command) -> Result<(), ServiceError> {
    let status =
        command
            .stdout(io::stderr())
            .status()
            .map_err(|source| ServiceError::NoScript {
                path: PROGRAM.into(),
                source,
            })?;
    if status.success() {
        Ok(())
    } else {
        Err(ServiceError::Failed { action })
    }
}

fn full_path(folder: &Path) -> io::Result<String> {
    let folder = folder.canonicalize()?.display().to_string();
    Ok(folder.trim_start_matches(r"\\?\").to_owned())
}

fn definition(repo: &str, folder: &str) -> String {
    let folder = folder
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        include_str!("task/definition.xml"),
        repo = repo,
        folder = folder
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_restarts_every_minute_without_a_time_limit() {
        let task = definition("me/App", r"C:\Users\me\.runnerpad\repos\me__App");
        assert!(task.contains("<Interval>PT1M</Interval>"));
        assert!(task.contains("<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>"));
        assert!(task.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(task.contains("GitHub Actions runner for me/App"));
        assert!(task.contains(
            r"<WorkingDirectory>C:\Users\me\.runnerpad\repos\me__App</WorkingDirectory>"
        ));
    }

    #[test]
    fn a_task_can_use_a_folder_with_special_characters() {
        let task = definition("me/App", "C:\\R&D <\u{f6}>");
        assert!(
            task.contains("<WorkingDirectory>C:\\R&amp;D &lt;\u{f6}&gt;</WorkingDirectory>"),
            "{task}"
        );
    }
}
