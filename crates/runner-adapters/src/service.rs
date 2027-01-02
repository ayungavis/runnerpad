use std::{io, path::PathBuf, process::Command};

use runner::{InstalledRunner, ServiceManager, ServiceState};

use crate::{
    launchd,
    program::{self, Ran},
    systemd, task,
};

#[derive(Debug)]
pub struct SystemServices;

impl ServiceManager for SystemServices {
    fn state(&self, service: &str) -> ServiceState {
        if cfg!(target_os = "linux") {
            return systemd::state(service);
        }
        if cfg!(windows) {
            return task::state(service);
        }
        if !cfg!(target_os = "macos") {
            return ServiceState::Unknown;
        }
        match Command::new("launchctl").args(["list", service]).output() {
            Ok(output) if !output.status.success() => ServiceState::Stopped,
            Ok(output) if String::from_utf8_lossy(&output.stdout).contains("\"PID\"") => {
                ServiceState::Running
            }
            Ok(_) => ServiceState::Exited,
            Err(_) => ServiceState::Unknown,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error("could not {action} the service")]
    Failed {
        action: &'static str,
        output: String,
    },
    #[error("could not run {path}")]
    NoScript { path: PathBuf, source: io::Error },
    #[error("could not write the service's files")]
    NoFile { source: io::Error },
    #[error("this session cannot reach systemd, which keeps the runner going")]
    NoSystemd,
    #[error("the runner is not registered on GitHub")]
    NotRegistered,
}

impl SystemServices {
    #[must_use]
    pub fn keep_after_logout(&self) -> bool {
        !cfg!(target_os = "linux") || systemd::keep_after_logout()
    }

    pub fn install(&self, runner: &InstalledRunner) -> Result<(), ServiceError> {
        if cfg!(target_os = "linux") {
            systemd::install(runner)
        } else if cfg!(windows) {
            task::install(runner)
        } else {
            run_script(runner, "install")?;
            self.restart_automatically(runner)
        }
    }

    pub fn restart_automatically(&self, runner: &InstalledRunner) -> Result<(), ServiceError> {
        if cfg!(target_os = "linux") {
            systemd::restart_automatically(runner)
        } else {
            launchd::restart_automatically(runner).map_err(|source| ServiceError::NoFile { source })
        }
    }

    #[must_use]
    pub fn never_restarts(&self, runner: &InstalledRunner) -> bool {
        if cfg!(target_os = "linux") {
            systemd::never_restarts(runner)
        } else {
            launchd::never_restarts(runner)
        }
    }

    pub fn start(&self, runner: &InstalledRunner) -> Result<(), ServiceError> {
        if cfg!(target_os = "linux") {
            systemd::start(runner)
        } else if cfg!(windows) {
            task::start(runner)
        } else {
            run_script(runner, "start")
        }
    }

    pub fn stop(&self, runner: &InstalledRunner) -> Result<(), ServiceError> {
        if cfg!(target_os = "linux") {
            systemd::stop(runner)
        } else if cfg!(windows) {
            task::stop(runner)
        } else {
            run_script(runner, "stop")
        }
    }

    pub fn uninstall(&self, runner: &InstalledRunner) -> Result<(), ServiceError> {
        if cfg!(target_os = "linux") {
            systemd::uninstall(runner)
        } else if cfg!(windows) {
            task::uninstall(runner)
        } else {
            run_script(runner, "uninstall")
        }
    }
}

pub(crate) fn service_name(runner: &InstalledRunner) -> Option<String> {
    let repo = runner.repo.to_string().replace('/', "-");
    let agent_name: String = runner
        .agent_name
        .as_deref()?
        .chars()
        .map(|c| match c {
            '-' | '_' | '.' => c,
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        })
        .collect();
    Some(format!("actions.runner.{repo}.{agent_name}"))
}

fn run_script(runner: &InstalledRunner, action: &'static str) -> Result<(), ServiceError> {
    let path = runner.folder.join("svc.sh");
    let mut command = Command::new(&path);
    command.arg(action).current_dir(&runner.folder);
    control(action, path, command)
}

pub(crate) fn control(
    action: &'static str,
    path: PathBuf,
    command: Command,
) -> Result<(), ServiceError> {
    match program::run(command, None) {
        Ok(Ran::Well) => Ok(()),
        Ok(Ran::Failed { output }) => Err(ServiceError::Failed { action, output }),
        Err(source) => Err(ServiceError::NoScript { path, source }),
    }
}
