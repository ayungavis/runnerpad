use std::{
    fs, io,
    path::{Path, PathBuf},
};

use runner::{InstalledRunner, RepoName};
use serde::Deserialize;

#[derive(Debug, thiserror::Error)]
#[error("could not read {path}")]
pub struct StoreError {
    path: PathBuf,
    source: io::Error,
}

#[derive(Debug, Clone)]
pub struct RunnerHome(PathBuf);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentConfig {
    agent_name: String,
}

impl RunnerHome {
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self(path)
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn find(&self, repo: &RepoName) -> Result<Option<InstalledRunner>, StoreError> {
        Ok(self
            .installed()?
            .into_iter()
            .find(|runner| runner.repo.folder().eq_ignore_ascii_case(&repo.folder())))
    }

    pub fn installed(&self) -> Result<Vec<InstalledRunner>, StoreError> {
        let repos = self.0.join("repos");
        let failed = |source| StoreError {
            path: repos.clone(),
            source,
        };
        let entries = match fs::read_dir(&repos) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(failed(error)),
        };
        let mut runners = Vec::new();
        for entry in entries {
            let folder = entry.map_err(failed)?.path();
            let repo = folder
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| RepoName::from_folder(name).ok());
            if let Some(repo) = repo.filter(|_| folder.is_dir()) {
                runners.push(InstalledRunner {
                    repo,
                    agent_name: agent_name(&folder)?,
                    service: service_name(&folder)?,
                    folder,
                });
            }
        }
        runners.sort_by(|a, b| a.repo.cmp(&b.repo));
        Ok(runners)
    }
}

fn agent_name(folder: &Path) -> Result<Option<String>, StoreError> {
    let Some(config) = read_optional(folder.join(".runner"))? else {
        return Ok(None);
    };
    let config = config.trim_start_matches('\u{feff}');
    Ok(serde_json::from_str::<AgentConfig>(config)
        .ok()
        .map(|config| config.agent_name))
}

fn service_name(folder: &Path) -> Result<Option<String>, StoreError> {
    let definition = read_optional(folder.join(".service"))?;
    Ok(definition.and_then(|path| {
        let name = Path::new(path.trim()).file_name()?.to_str()?;
        Some(name.trim_end_matches(".plist").to_owned())
    }))
}

fn read_optional(path: PathBuf) -> Result<Option<String>, StoreError> {
    match fs::read_to_string(&path) {
        Ok(content) => Ok(Some(content)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(StoreError { path, source }),
    }
}
