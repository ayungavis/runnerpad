use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use runner::{InstalledRunner, ServiceState};

use crate::{ServiceError, registration::remove_file, user::user_id};

pub fn state(service: &str) -> ServiceState {
    let output = systemctl()
        .args(["show", service, "--property=LoadState"])
        .args(["--property=ActiveState", "--property=SubState"])
        .output();
    let Some(output) = output.ok().filter(|output| output.status.success()) else {
        return ServiceState::Unknown;
    };
    let properties = String::from_utf8_lossy(&output.stdout);
    if properties.contains("LoadState=not-found") {
        ServiceState::NotInstalled
    } else if properties.contains("ActiveState=failed")
        || properties.contains("SubState=auto-restart")
    {
        ServiceState::Exited
    } else if properties.contains("ActiveState=inactive") {
        ServiceState::Stopped
    } else {
        ServiceState::Running
    }
}

pub fn install(runner: &InstalledRunner) -> Result<(), ServiceError> {
    let agent_name = runner
        .agent_name
        .as_deref()
        .ok_or(ServiceError::NotRegistered)?;
    let repo = runner.repo.to_string().replace('/', "-");
    let agent_name: String = agent_name
        .chars()
        .map(|c| match c {
            '-' | '_' | '.' => c,
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        })
        .collect();
    let service = format!("actions.runner.{repo}.{agent_name}.service");
    if !is_reachable() {
        return Err(ServiceError::NoSystemd);
    }
    write_files(runner, &service).map_err(|source| ServiceError::NoFile { source })?;
    run("install", &["enable", &service])?;
    fs::write(runner.folder.join(".service"), format!("{service}\n"))
        .map_err(|source| ServiceError::NoFile { source })
}

pub fn restart_automatically(runner: &InstalledRunner) -> Result<(), ServiceError> {
    write_unit(runner, name(runner)?).map_err(|source| ServiceError::NoFile { source })?;
    run("update", &["daemon-reload"])
}

pub fn never_restarts(runner: &InstalledRunner) -> bool {
    let Ok(service) = name(runner) else {
        return false;
    };
    systemctl()
        .args(["show", service, "--property=Restart"])
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains("Restart=no"))
}

pub fn start(runner: &InstalledRunner) -> Result<(), ServiceError> {
    run("start", &["start", name(runner)?])
}

pub fn stop(runner: &InstalledRunner) -> Result<(), ServiceError> {
    let service = name(runner)?;
    run("stop", &["stop", service])?;
    run("stop", &["reset-failed", service])
}

pub fn uninstall(runner: &InstalledRunner) -> Result<(), ServiceError> {
    let service = name(runner)?;
    let file = units()
        .map_err(|source| ServiceError::NoFile { source })?
        .join(service);
    if file.exists() {
        run("uninstall", &["disable", service])?;
        fs::remove_file(file).map_err(|source| ServiceError::NoFile { source })?;
    }
    run("uninstall", &["daemon-reload"])?;
    remove_file(&runner.folder.join(".service")).map_err(|source| ServiceError::NoFile { source })
}

fn name(runner: &InstalledRunner) -> Result<&str, ServiceError> {
    runner.service.as_deref().ok_or(ServiceError::NotRegistered)
}

fn write_files(runner: &InstalledRunner, service: &str) -> io::Result<()> {
    let folder = &runner.folder;
    fs::copy(folder.join("bin/runsvc.sh"), folder.join("runsvc.sh"))?;
    write_unit(runner, service)
}

fn write_unit(runner: &InstalledRunner, service: &str) -> io::Result<()> {
    let units = units()?;
    fs::create_dir_all(&units)?;
    fs::write(
        units.join(service),
        unit(&runner.repo.to_string(), &runner.folder),
    )
}

fn units() -> io::Result<PathBuf> {
    env::home_dir()
        .map(|home| home.join(".config/systemd/user"))
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}

fn unit(repo: &str, folder: &Path) -> String {
    let folder = folder.display().to_string().replace('%', "%%");
    let program = folder.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "[Unit]\n\
         Description=GitHub Actions runner for {repo}\n\
         StartLimitIntervalSec=0\n\
         \n\
         [Service]\n\
         ExecStart=\"{program}/runsvc.sh\"\n\
         WorkingDirectory={folder}\n\
         Restart=always\n\
         RestartSec=60\n\
         KillMode=process\n\
         KillSignal=SIGTERM\n\
         TimeoutStopSec=5min\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n"
    )
}

fn run(action: &'static str, arguments: &[&str]) -> Result<(), ServiceError> {
    let status = systemctl()
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(io::stderr())
        .status();
    if status.is_ok_and(|status| status.success()) {
        Ok(())
    } else if is_reachable() {
        Err(ServiceError::Failed { action })
    } else {
        Err(ServiceError::NoSystemd)
    }
}

#[must_use]
pub fn is_reachable() -> bool {
    systemctl()
        .arg("show-environment")
        .output()
        .is_ok_and(|output| output.status.success())
}

fn systemctl() -> Command {
    let mut command = Command::new("systemctl");
    command.arg("--user");
    if env::var_os("XDG_RUNTIME_DIR").is_none() {
        let folder = user_id().map(|user| PathBuf::from(format!("/run/user/{user}")));
        if let Some(folder) = folder.filter(|folder| folder.is_dir()) {
            command.env("XDG_RUNTIME_DIR", folder);
        }
    }
    command
}

pub fn keep_after_logout() -> bool {
    is_lingering() || {
        let _ = Command::new("loginctl")
            .args(["--no-ask-password", "enable-linger"])
            .output();
        is_lingering()
    }
}

#[must_use]
pub fn is_lingering() -> bool {
    let Some(user) = user_id() else { return false };
    Command::new("loginctl")
        .args(["show-user", &user.to_string(), "--property=Linger"])
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains("Linger=yes"))
}

#[must_use]
pub fn shared_libraries() -> Option<String> {
    ["ldconfig", "/sbin/ldconfig"].iter().find_map(|program| {
        let output = Command::new(program).arg("-p").output().ok()?;
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    })
}
