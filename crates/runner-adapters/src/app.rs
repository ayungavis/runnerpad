use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use flate2::read::GzDecoder;
use runner::GitHubError;
use sha2::{Digest, Sha256};
use tar::Archive;

use crate::{AppRelease, GitHubApi, RunnerHome};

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
        is_app(&self.path().join("dist/current"))
    }

    pub fn install_app(&self, github: &GitHubApi, release: &AppRelease) -> Result<(), AppError> {
        let dist = self.path().join("dist");
        if !self.has_app(release) {
            let staging = dist.join(".download");
            let installed = download_app(&dist, &staging, github, release);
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
) -> Result<(), AppError> {
    let failed = |source| store_error(dist, source);
    remove_folder(staging).map_err(failed)?;
    fs::create_dir_all(staging).map_err(failed)?;
    let archive = staging.join(&release.file);
    let mut file = File::create(&archive).map_err(failed)?;
    github
        .download(&release.url)
        .and_then(|mut body| io::copy(&mut body, &mut file))
        .map_err(|source| AppError::Download {
            file: release.file.clone(),
            source,
        })?;
    if sha256(&archive).map_err(failed)? != release.digest {
        return Err(AppError::ChecksumMismatch(release.file.clone()));
    }
    let app = staging.join("app");
    fs::create_dir(&app).map_err(failed)?;
    let mut contents = Archive::new(GzDecoder::new(File::open(&archive).map_err(failed)?));
    for entry in contents.entries().map_err(failed)? {
        let is_inside = entry
            .and_then(|mut entry| entry.unpack_in(&app))
            .map_err(failed)?;
        if !is_inside {
            return Err(AppError::UnsafeArchive(release.file.clone()));
        }
    }
    if !is_app(&app) {
        return Err(AppError::NotAnApp(release.file.clone()));
    }
    let installed = dist.join(&release.version);
    remove_folder(&installed).map_err(failed)?;
    fs::rename(&app, installed).map_err(failed)
}

fn is_app(folder: &Path) -> bool {
    folder.join("config.sh").is_file()
}

pub(crate) fn remove_folder(path: &Path) -> io::Result<()> {
    let removed = fs::remove_dir_all(path).or_else(|error| {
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

#[cfg(not(unix))]
fn unlock_folders(_folder: &Path) -> io::Result<()> {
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
fn link_current(_dist: &Path, _version: &str) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}
