use std::{
    io,
    path::PathBuf,
    process::{Command, Stdio},
};

use runner::{InstalledRunner, ServiceManager, ServiceState};

#[derive(Debug)]
pub struct SystemServices;

impl ServiceManager for SystemServices {
    fn state(&self, service: &str) -> ServiceState {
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
    #[error("the service script could not {action} the service")]
    Failed { action: &'static str },
    #[error("could not run {path}")]
    NoScript { path: PathBuf, source: io::Error },
}

impl SystemServices {
    pub fn install(&self, runner: &InstalledRunner) -> Result<(), ServiceError> {
        run_script(runner, "install")
    }

    pub fn start(&self, runner: &InstalledRunner) -> Result<(), ServiceError> {
        run_script(runner, "start")
    }

    pub fn stop(&self, runner: &InstalledRunner) -> Result<(), ServiceError> {
        run_script(runner, "stop")
    }

    pub fn uninstall(&self, runner: &InstalledRunner) -> Result<(), ServiceError> {
        run_script(runner, "uninstall")
    }
}

fn run_script(runner: &InstalledRunner, action: &'static str) -> Result<(), ServiceError> {
    let path = runner.folder.join("svc.sh");
    Command::new(&path)
        .arg(action)
        .current_dir(&runner.folder)
        .stdin(Stdio::null())
        .stdout(io::stderr())
        .status()
        .map_err(|source| ServiceError::NoScript { path, source })
        .and_then(|status| {
            if status.success() {
                Ok(())
            } else {
                Err(ServiceError::Failed { action })
            }
        })
}
