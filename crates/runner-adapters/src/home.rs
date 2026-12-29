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

    #[must_use]
    pub fn folder(&self, repo: &RepoName, instance: u32) -> PathBuf {
        let repos = self.0.join("repos");
        match instance {
            1 => repos.join(repo.folder()),
            instance => repos.join(instance.to_string()).join(repo.folder()),
        }
    }

    pub fn find_all(&self, repo: &RepoName) -> Result<Vec<InstalledRunner>, StoreError> {
        let mut runners = self.installed()?;
        runners.retain(|runner| is_same_repo(&runner.repo, repo));
        Ok(runners)
    }

    pub fn installed(&self) -> Result<Vec<InstalledRunner>, StoreError> {
        let folders = folders(&self.0.join("repos"))?;
        let mut runners = Vec::new();
        for (name, folder) in &folders {
            if let Some(instance) = extra_instance(name) {
                for (name, folder) in self::folders(folder)? {
                    runners.extend(read_runner(&name, folder, instance)?);
                }
            } else {
                runners.extend(read_runner(name, folder.clone(), 1)?);
            }
        }
        let repos: Vec<_> = runners.iter().map(|runner| runner.repo.clone()).collect();
        for runner in &mut runners {
            runner.runners_of_repo = repos
                .iter()
                .filter(|repo| is_same_repo(repo, &runner.repo))
                .count();
        }
        runners.sort_by(|a, b| (&a.repo, a.instance).cmp(&(&b.repo, b.instance)));
        Ok(runners)
    }
}

fn folders(parent: &Path) -> Result<Vec<(String, PathBuf)>, StoreError> {
    let failed = |source| StoreError {
        path: parent.to_owned(),
        source,
    };
    let entries = match fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(failed(error)),
    };
    let mut folders = Vec::new();
    for entry in entries {
        let entry = entry.map_err(failed)?;
        if let Ok(name) = entry.file_name().into_string()
            && entry.path().is_dir()
        {
            folders.push((name, entry.path()));
        }
    }
    Ok(folders)
}

fn is_same_repo(a: &RepoName, b: &RepoName) -> bool {
    a.folder().eq_ignore_ascii_case(&b.folder())
}

fn extra_instance(folder: &str) -> Option<u32> {
    folder
        .parse()
        .ok()
        .filter(|instance: &u32| *instance > 1 && instance.to_string() == folder)
}

fn read_runner(
    name: &str,
    folder: PathBuf,
    instance: u32,
) -> Result<Option<InstalledRunner>, StoreError> {
    let Ok(repo) = RepoName::from_folder(name) else {
        return Ok(None);
    };
    Ok(Some(InstalledRunner {
        repo,
        instance,
        runners_of_repo: 1,
        agent_name: agent_name(&folder)?,
        service: service_name(&folder)?,
        folder,
    }))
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
