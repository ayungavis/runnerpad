use std::path::PathBuf;

use serde::Serialize;

use crate::RepoName;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GitHubStatus {
    Online,
    Offline,
    NotRegistered,
    NotConfigured,
    Unknown,
}

impl GitHubStatus {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Offline => "offline",
            Self::NotRegistered => "not_registered",
            Self::NotConfigured => "not_configured",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceState {
    Running,
    Exited,
    Stopped,
    NotInstalled,
    Unknown,
}

impl ServiceState {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Exited => "exited",
            Self::Stopped => "stopped",
            Self::NotInstalled => "not_installed",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone)]
pub struct InstalledRunner {
    pub repo: RepoName,
    pub instance: u32,
    pub runners_of_repo: usize,
    pub folder: PathBuf,
    pub agent_name: Option<String>,
    pub service: Option<String>,
}

impl InstalledRunner {
    #[must_use]
    pub fn title(&self) -> String {
        match self.instance {
            1 => self.repo.to_string(),
            instance => format!("{} #{instance}", self.repo),
        }
    }

    #[must_use]
    pub fn arguments(&self) -> String {
        if self.runners_of_repo == 1 {
            self.repo.to_string()
        } else {
            format!("{} --instance {}", self.repo, self.instance)
        }
    }

    #[must_use]
    pub fn register_again(&self) -> String {
        let count = match self.runners_of_repo {
            1 => String::new(),
            runners => format!(" --count {runners}"),
        };
        format!(
            "runnerpad remove {} --local (this deletes its checkouts), then: runnerpad up {}{count}",
            self.arguments(),
            self.repo
        )
    }
}

#[must_use]
pub fn missing_instances(present: &[u32], count: usize) -> Vec<u32> {
    (1..)
        .filter(|instance| !present.contains(instance))
        .take(count.saturating_sub(present.len()))
        .collect()
}

#[derive(Debug, Clone)]
pub struct RegisteredRunner {
    pub name: String,
    pub online: bool,
    pub busy: bool,
    pub labels: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GitHubError {
    #[error("GitHub rejected the login")]
    Unauthorized,
    #[error("the repo was not found, or you lack admin access")]
    NoAccess,
    #[error("GitHub request failed: {0}")]
    Unavailable(String),
}

pub trait GitHub {
    fn runners(&self, repo: &RepoName) -> Result<Vec<RegisteredRunner>, GitHubError>;
    fn is_private(&self, repo: &RepoName) -> Result<bool, GitHubError>;
}

pub trait ServiceManager {
    fn state(&self, service: &str) -> ServiceState;
}

#[derive(Debug, Clone)]
pub struct RunnerReport {
    pub runner: InstalledRunner,
    pub status: GitHubStatus,
    pub busy: Option<bool>,
    pub labels: Vec<String>,
    pub service: ServiceState,
    pub error: Option<GitHubError>,
}

pub fn service_state(runner: &InstalledRunner, services: &impl ServiceManager) -> ServiceState {
    runner
        .service
        .as_deref()
        .map_or(ServiceState::NotInstalled, |name| services.state(name))
}

pub fn inspect(
    runner: InstalledRunner,
    github: &impl GitHub,
    services: &impl ServiceManager,
) -> RunnerReport {
    let service = service_state(&runner, services);
    let mut report = RunnerReport {
        status: GitHubStatus::NotConfigured,
        busy: None,
        labels: Vec::new(),
        service,
        error: None,
        runner,
    };
    let Some(agent_name) = &report.runner.agent_name else {
        return report;
    };
    match github.runners(&report.runner.repo) {
        Ok(registered) => {
            report.status = GitHubStatus::NotRegistered;
            if let Some(found) = registered.into_iter().find(|r| r.name == *agent_name) {
                report.status = if found.online {
                    GitHubStatus::Online
                } else {
                    GitHubStatus::Offline
                };
                report.busy = Some(found.busy);
                report.labels = found.labels;
            }
        }
        Err(error) => {
            report.status = GitHubStatus::Unknown;
            report.error = Some(error);
        }
    }
    report
}
