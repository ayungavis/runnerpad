use std::path::PathBuf;

use serde::Serialize;

use crate::{Fix, RepoName};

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
    pub fn register_again(&self) -> Fix {
        let count = match self.runners_of_repo {
            1 => String::new(),
            runners => format!(" --count {runners}"),
        };
        let remove = format!("runnerpad remove {} --local", self.arguments());
        let up = format!("runnerpad up {}{count}", self.repo);
        Fix::text(format!("{remove} (this deletes its checkouts), then: {up}"))
            .with_commands([remove, up])
            .after_asking()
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
    #[error("GitHub's limit for requests is reached")]
    RateLimited { minutes: Option<u64> },
    #[error("could not reach GitHub: {0}")]
    Unreachable(String),
    #[error("GitHub has a problem (status {0})")]
    Unavailable(u16),
    #[error("GitHub gave an unexpected answer: {0}")]
    Unexpected(String),
}

impl GitHubError {
    #[must_use]
    pub fn is_temporary(&self) -> bool {
        matches!(self, Self::Unreachable(_) | Self::Unavailable(_))
    }

    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unauthorized => "login_rejected",
            Self::NoAccess => "no_access",
            Self::RateLimited { .. } => "rate_limited",
            Self::Unreachable(_) => "github_unreachable",
            Self::Unavailable(_) => "github_unavailable",
            Self::Unexpected(_) => "github_error",
        }
    }

    #[must_use]
    pub fn fix(&self) -> Fix {
        match self {
            Self::Unauthorized => Fix::text("gh auth login, or replace GH_TOKEN if it is set")
                .with_commands(["gh auth login".to_owned()])
                .after_asking(),
            Self::NoAccess => {
                "check the repo's name, and that your GitHub login has admin access to it".into()
            }
            Self::RateLimited { minutes: Some(1) } => "wait 1 minute, then try again".into(),
            Self::RateLimited {
                minutes: Some(minutes),
            } => format!("wait {minutes} minutes, then try again").into(),
            Self::RateLimited { minutes: None } => "wait a few minutes, then try again".into(),
            Self::Unreachable(_) => "check your internet connection, then try again".into(),
            Self::Unavailable(_) => {
                "try again later; see https://www.githubstatus.com for known problems".into()
            }
            Self::Unexpected(_) => "try again, or update runnerpad".into(),
        }
    }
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
