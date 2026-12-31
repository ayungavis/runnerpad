use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use runner::{InstalledRunner, RepoName};
use secrecy::{ExposeSecret, SecretString};

use crate::{
    RunnerHome,
    app::{CONFIG_SCRIPT, remove_folder},
};

#[derive(Debug, thiserror::Error)]
pub enum RegisterError {
    #[error("the repo already has a runner in {0}")]
    Exists(PathBuf),
    #[error("could not read this machine's name")]
    NoHostName,
    #[error("GitHub's runner app could not register the runner")]
    Refused { library_script: PathBuf },
    #[error("GitHub's runner app could not unregister the runner")]
    NotUnregistered,
    #[error("could not delete {path}")]
    NotDeleted { path: PathBuf, source: io::Error },
    #[error("could not change {path}")]
    Folder { path: PathBuf, source: io::Error },
}

impl RunnerHome {
    #[must_use]
    pub fn library_script(&self) -> PathBuf {
        self.path().join("dist/current/bin/installdependencies.sh")
    }

    pub fn check_unused(&self, repo: &RepoName, instance: u32) -> Result<(), RegisterError> {
        let folder = self.folder(repo, instance);
        let is_used = [".runner", ".credentials", ".service", "_work"]
            .iter()
            .any(|file| match folder.join(file).symlink_metadata() {
                Ok(_) => true,
                Err(error) => error.kind() != io::ErrorKind::NotFound,
            });
        if is_used {
            Err(RegisterError::Exists(folder))
        } else {
            Ok(())
        }
    }

    pub fn unregister(
        &self,
        runner: &InstalledRunner,
        token: &SecretString,
    ) -> Result<(), RegisterError> {
        let status = config_script(&runner.folder, token)
            .arg("remove")
            .status()
            .map_err(|source| RegisterError::Folder {
                path: runner.folder.clone(),
                source,
            })?;
        if status.success() {
            Ok(())
        } else {
            Err(RegisterError::NotUnregistered)
        }
    }

    pub fn delete(&self, runner: &InstalledRunner) -> Result<(), RegisterError> {
        remove_file(&runner.folder.join(".runner"))
            .and_then(|()| remove_folder(&runner.folder))
            .map_err(|source| RegisterError::NotDeleted {
                path: runner.folder.clone(),
                source,
            })?;
        remove_empty_parent(&runner.folder, runner.instance);
        Ok(())
    }

    pub fn register(
        &self,
        repo: &RepoName,
        instance: u32,
        token: &SecretString,
    ) -> Result<(), RegisterError> {
        self.check_unused(repo, instance)?;
        let folder = self.folder(repo, instance);
        let failed = |source| RegisterError::Folder {
            path: folder.clone(),
            source,
        };
        let name = repo.runner_name(&host_name()?, instance);
        remove_folder(&folder).map_err(failed)?;
        let registered = copy_folder(&self.current_app(), &folder)
            .and_then(|()| configure(&folder, repo, &name, token));
        if matches!(registered, Ok(true)) {
            return Ok(());
        }
        remove_folder(&folder).map_err(failed)?;
        remove_empty_parent(&folder, instance);
        registered.map_err(failed)?;
        Err(RegisterError::Refused {
            library_script: self.library_script(),
        })
    }
}

fn configure(folder: &Path, repo: &RepoName, name: &str, token: &SecretString) -> io::Result<bool> {
    let mut command = config_script(folder, token);
    command
        .args(["--unattended", "--url"])
        .arg(format!("https://github.com/{repo}"))
        .args(["--name", name, "--labels", &repo.label()])
        .args(["--work", "_work", "--replace"]);
    Ok(command.status()?.success())
}

fn config_script(folder: &Path, token: &SecretString) -> Command {
    let mut command = Command::new(folder.join(CONFIG_SCRIPT));
    command
        .current_dir(folder)
        .env("ACTIONS_RUNNER_INPUT_TOKEN", token.expose_secret())
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .stdin(Stdio::null())
        .stdout(io::stderr());
    command
}

fn host_name() -> Result<String, RegisterError> {
    let name = if cfg!(target_os = "linux") {
        fs::read_to_string("/proc/sys/kernel/hostname")
    } else if cfg!(windows) {
        env::var("COMPUTERNAME").map_err(io::Error::other)
    } else {
        Command::new("scutil")
            .args(["--get", "LocalHostName"])
            .output()
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
    }
    .map_err(|_| RegisterError::NoHostName)?;
    let name = name.trim();
    if name.is_empty() {
        Err(RegisterError::NoHostName)
    } else {
        Ok(name.to_owned())
    }
}

fn remove_empty_parent(folder: &Path, instance: u32) {
    if instance > 1 {
        let _ = folder.parent().map(fs::remove_dir);
    }
}

pub(crate) fn remove_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else if kind.is_symlink() {
            copy_link(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn copy_link(from: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(from)?, to)
}

#[cfg(not(unix))]
fn copy_link(_from: &Path, _to: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}
