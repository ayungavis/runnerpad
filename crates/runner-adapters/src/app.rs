use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    thread,
};

use runner::GitHubError;
use sha2::{Digest, Sha256};

use crate::{AppRelease, GitHubApi, RunnerHome, github::RETRY_DELAYS};

pub(crate) const CONFIG_SCRIPT: &str = if cfg!(windows) {
    "config.cmd"
} else {
    "config.sh"
};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    GitHub(#[from] GitHubError),
    #[error("GitHub's latest runner app has an unexpected version: {0:?}")]
    UnexpectedVersion(String),
    #[error("no published checksum for {0}")]
    NoChecksum(String),
    #[error("checksum mismatch for {0}")]
    ChecksumMismatch(String),
    #[error("{0} contains an unsafe path")]
    UnsafeArchive(String),
    #[error("{0} is not a runner app")]
    NotAnApp(String),
    #[error("could not download {file}")]
    Download { file: String, source: io::Error },
    #[error("could not change {path}")]
    Store { path: PathBuf, source: io::Error },
}

impl RunnerHome {
    #[must_use]
    pub fn has_app(&self, release: &AppRelease) -> bool {
        is_app(&self.path().join("dist").join(&release.version))
    }

    #[must_use]
    pub fn has_current_app(&self) -> bool {
        is_app(&self.current_app())
    }

    pub(crate) fn current_app(&self) -> PathBuf {
        let dist = self.path().join("dist");
        let current = dist.join("current");
        if cfg!(windows) {
            fs::read_to_string(&current).map_or(current, |version| dist.join(version.trim()))
        } else {
            current
        }
    }

    pub fn install_app(
        &self,
        github: &GitHubApi,
        release: &AppRelease,
        on_progress: &dyn Fn(u64),
    ) -> Result<(), AppError> {
        let dist = self.path().join("dist");
        if !self.has_app(release) {
            let staging = dist.join(".download");
            let mut installed = download_app(&dist, &staging, github, release, on_progress);
            for delay in RETRY_DELAYS {
                if !matches!(installed, Err(AppError::Download { .. })) {
                    break;
                }
                thread::sleep(delay);
                installed = download_app(&dist, &staging, github, release, on_progress);
            }
            let cleaned = fs::remove_dir_all(&staging);
            installed?;
            cleaned.map_err(|source| store_error(&dist, source))?;
        }
        link_current(&dist, &release.version).map_err(|source| store_error(&dist, source))
    }
}

fn download_app(
    dist: &Path,
    staging: &Path,
    github: &GitHubApi,
    release: &AppRelease,
    on_progress: &dyn Fn(u64),
) -> Result<(), AppError> {
    let failed = |source| store_error(dist, source);
    remove_folder(staging).map_err(failed)?;
    fs::create_dir_all(staging).map_err(failed)?;
    let archive = staging.join(&release.file);
    let mut file = File::create(&archive).map_err(failed)?;
    github
        .download(&release.url)
        .and_then(|(body, size)| copy(body, &mut file, size, on_progress))
        .map_err(|source| AppError::Download {
            file: release.file.clone(),
            source,
        })?;
    if sha256(&archive).map_err(failed)? != release.digest {
        return Err(AppError::ChecksumMismatch(release.file.clone()));
    }
    let app = staging.join("app");
    fs::create_dir(&app).map_err(failed)?;
    if !unpack(&archive, &app).map_err(failed)? {
        return Err(AppError::UnsafeArchive(release.file.clone()));
    }
    if !is_app(&app) {
        return Err(AppError::NotAnApp(release.file.clone()));
    }
    let installed = dist.join(&release.version);
    remove_folder(&installed).map_err(failed)?;
    fs::rename(&app, installed).map_err(failed)
}

fn copy(
    mut from: impl Read,
    to: &mut File,
    size: Option<u64>,
    on_progress: &dyn Fn(u64),
) -> io::Result<()> {
    let mut buffer = vec![0; 1 << 16];
    let mut copied = 0;
    let mut percent = 0;
    loop {
        let read = from.read(&mut buffer)?;
        if read == 0 {
            return Ok(());
        }
        to.write_all(&buffer[..read])?;
        copied += read as u64;
        let now = size.map_or(0, |size| copied * 100 / size.max(1));
        if now > percent {
            percent = now;
            on_progress(percent);
        }
    }
}

#[cfg(unix)]
fn unpack(archive: &Path, folder: &Path) -> io::Result<bool> {
    let archive = flate2::read::GzDecoder::new(File::open(archive)?);
    for entry in tar::Archive::new(archive).entries()? {
        if !entry?.unpack_in(folder)? {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(not(unix))]
fn unpack(archive: &Path, folder: &Path) -> io::Result<bool> {
    let mut archive = zip::ZipArchive::new(File::open(archive)?)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let Some(path) = entry.enclosed_name() else {
            return Ok(false);
        };
        let path = folder.join(path);
        if entry.is_dir() {
            fs::create_dir_all(path)?;
        } else {
            path.parent().map(fs::create_dir_all).transpose()?;
            io::copy(&mut entry, &mut File::create(path)?)?;
        }
    }
    Ok(true)
}

fn is_app(folder: &Path) -> bool {
    folder.join(CONFIG_SCRIPT).is_file()
}

pub(crate) fn remove_folder(path: &Path) -> io::Result<()> {
    let removed = fs::remove_dir_all(path);
    #[cfg(unix)]
    let removed = removed.or_else(|error| {
        if error.kind() == io::ErrorKind::PermissionDenied {
            unlock_folders(path)?;
            fs::remove_dir_all(path)
        } else {
            Err(error)
        }
    });
    match removed {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(unix)]
fn unlock_folders(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut pending = vec![folder.to_owned()];
    while let Some(folder) = pending.pop() {
        if !folder.symlink_metadata()?.is_dir() {
            continue;
        }
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700))?;
        for entry in fs::read_dir(&folder)? {
            pending.push(entry?.path());
        }
    }
    Ok(())
}

fn sha256(file: &Path) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut reader = File::open(file)?;
    let mut buffer = vec![0; 1 << 16];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .fold("sha256:".to_owned(), |hex, byte| {
            hex + &format!("{byte:02x}")
        }))
}

fn store_error(path: &Path, source: io::Error) -> AppError {
    AppError::Store {
        path: path.to_owned(),
        source,
    }
}

#[cfg(unix)]
fn link_current(dist: &Path, version: &str) -> io::Result<()> {
    let next = dist.join(".current");
    if next.is_symlink() {
        fs::remove_file(&next)?;
    }
    std::os::unix::fs::symlink(version, &next)?;
    fs::rename(next, dist.join("current"))
}

#[cfg(not(unix))]
fn link_current(dist: &Path, version: &str) -> io::Result<()> {
    let next = dist.join(".current");
    fs::write(&next, version)?;
    fs::rename(next, dist.join("current"))
}
