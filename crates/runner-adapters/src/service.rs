use std::process::Command;

use runner::{ServiceManager, ServiceState};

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
