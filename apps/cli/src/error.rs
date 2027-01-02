use std::{io, path::PathBuf};

use runner::{Fix, GitHubError, RepoName};
use runner_adapters::{
    AppError, InvalidApiUrl, LockError, LoginError, RegisterError, ServiceError, StoreError,
};

pub const ROOT_HELP: &str =
    "use a normal user without sudo; on a server, create a separate user for runners";
pub const SYSTEMD_HELP: &str = "log in as this user over SSH or at the console, then try again; \
     in a container, use: runnerpad run OWNER/REPO";

const NOT_CLEANED_HELP: &str = if cfg!(windows) {
    "read the warnings above, close programs that use those files and try again, \
     then check with: runnerpad doctor"
} else {
    "read the warnings above; files that a container made may need sudo to delete, \
     then check with: runnerpad doctor"
};

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("no home folder found")]
    NoHome,
    #[error(transparent)]
    Login(#[from] LoginError),
    #[error(transparent)]
    ApiUrl(#[from] InvalidApiUrl),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    App(#[from] AppError),
    #[error(transparent)]
    Lock(#[from] LockError),
    #[error(transparent)]
    GitHub(#[from] GitHubError),
    #[error(transparent)]
    Register(#[from] RegisterError),
    #[error("{0} is public, so a stranger's pull request could run code on this machine")]
    PublicRepo(RepoName),
    #[error("there is no runner for {repo}{}", number(*instance))]
    NoRunner {
        repo: RepoName,
        instance: Option<u32>,
    },
    #[error("{repo} has {count} runners: {instances}")]
    SeveralRunners {
        repo: RepoName,
        count: usize,
        instances: String,
        other_choice: &'static str,
    },
    #[error(transparent)]
    Service(#[from] ServiceError),
    #[error("the runner for {runner} did not stay running")]
    NotRunning { runner: String, logs: PathBuf },
    #[error("the runner for {0} is running a job")]
    Busy(String),
    #[error("could not get permission from GitHub to remove the runner for {repo}")]
    RemovalRefused {
        repo: RepoName,
        arguments: String,
        source: GitHubError,
    },
    #[error("no GitHub repo found in this folder")]
    NoRepo,
    #[error("the runner for {runner} is no longer registered on GitHub")]
    LostRegistration { runner: String, fix: Fix },
    #[error("the runner for {runner} did not come online in time")]
    NotOnline { runner: String, logs: PathBuf },
    #[error("could not clean {path}")]
    Clean { path: PathBuf, source: io::Error },
    #[error("runners not cleaned: {0}")]
    NotCleaned(usize),
    #[error("GitHub's runner app does not run as root")]
    Root,
    #[error("runnerpad does not support this system")]
    Unsupported,
    #[error("problems found: {0}")]
    ProblemsFound(usize),
    #[error("could not write the output")]
    Output(#[from] io::Error),
}

impl CliError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoHome => "no_home",
            Self::Login(error) => login_code(error),
            Self::ApiUrl(_) => "insecure_api_url",
            Self::Store(_) => "unreadable_runners",
            Self::App(AppError::GitHub(error)) | Self::GitHub(error) => error.code(),
            Self::App(AppError::Download { .. }) => "download_failed",
            Self::App(_) => "app_not_installed",
            Self::Lock(LockError::Busy) => "locked",
            Self::Lock(LockError::Failed(_)) => "lock_failed",
            Self::Register(error) => match error {
                RegisterError::Exists(_) => "runner_exists",
                RegisterError::NotUnregistered { .. } | RegisterError::NotDeleted { .. } => {
                    "not_removed"
                }
                _ => "registration_failed",
            },
            Self::PublicRepo(_) => "public_repo",
            Self::NoRunner { .. } => "no_runner",
            Self::SeveralRunners { .. } => "several_runners",
            Self::Service(ServiceError::NoSystemd) => "no_systemd",
            Self::Service(_) => "service_failed",
            Self::NotRunning { .. } => "not_running",
            Self::Busy(_) => "busy",
            Self::RemovalRefused { .. } => "removal_refused",
            Self::NoRepo => "no_repo",
            Self::LostRegistration { .. } => "not_registered",
            Self::NotOnline { .. } => "not_online",
            Self::Clean { .. } | Self::NotCleaned(_) => "not_cleaned",
            Self::Root => "root",
            Self::Unsupported => "unsupported_system",
            Self::ProblemsFound(_) => "problems_found",
            Self::Output(_) => "output_failed",
        }
    }

    pub fn output(&self) -> Option<&str> {
        match self {
            Self::Register(
                RegisterError::Refused { output, .. } | RegisterError::NotUnregistered { output },
            )
            | Self::Service(ServiceError::Failed { output, .. }) => Some(output),
            _ => None,
        }
    }

    pub fn fix(&self) -> Fix {
        match self {
            Self::NoHome => "set RUNNERPAD_HOME to a folder for the runners".into(),
            Self::Login(error) => login_fix(error),
            Self::ApiUrl(_) => "check GITHUB_API_URL".into(),
            Self::Store(_) => "check that you can read RUNNERPAD_HOME".into(),
            Self::App(AppError::GitHub(error)) | Self::GitHub(error) => error.fix(),
            Self::App(_) => {
                Fix::text("check your connection and free disk space, then run: runnerpad update")
                    .with_commands(["runnerpad update".to_owned()])
            }
            Self::Lock(LockError::Busy) => {
                "wait for the other command to finish, then try again".into()
            }
            Self::Lock(LockError::Failed(_)) => {
                "check that you can write to RUNNERPAD_HOME, or to ~/.runnerpad if it is not set"
                    .into()
            }
            Self::Register(error) => register_fix(error),
            Self::PublicRepo(_) => {
                Fix::text("make the repo private, or accept the risk with --allow-public")
                    .after_asking()
            }
            Self::NoRunner { repo, .. } => format!(
                "see your runners with: runnerpad list, or add one with: runnerpad up {repo}"
            )
            .into(),
            Self::SeveralRunners { other_choice, .. } => {
                format!("choose one with --instance NUMBER{other_choice}").into()
            }
            Self::Service(ServiceError::NoSystemd) => SYSTEMD_HELP.into(),
            Self::Service(_) => {
                check_with_doctor("read the output above, then check with: runnerpad doctor")
            }
            Self::NotRunning { logs, .. } => check_with_doctor(format!(
                "read the newest log in {}, then check with: runnerpad doctor",
                logs.display()
            )),
            Self::Busy(_) => {
                "wait for the job to finish, or cancel it on GitHub, then try again".into()
            }
            Self::RemovalRefused { arguments, .. } => {
                let command = format!("runnerpad remove {arguments} --local");
                Fix::text(format!(
                    "if the repo is gone or you lost access, use: {command}"
                ))
                .with_commands([command])
                .after_asking()
            }
            Self::NoRepo => {
                "run this inside a clone of a GitHub repo, or use: runnerpad up OWNER/REPO".into()
            }
            Self::LostRegistration { fix, .. } => fix.clone(),
            Self::NotOnline { logs, .. } => check_with_doctor(format!(
                "check with: runnerpad doctor, or read the newest log in {}",
                logs.display()
            )),
            Self::Clean { .. } | Self::NotCleaned(_) => check_with_doctor(NOT_CLEANED_HELP),
            Self::Root => Fix::text(ROOT_HELP).after_asking(),
            Self::Unsupported => "use a Mac, Linux or Windows on an x64 or ARM64 processor".into(),
            Self::ProblemsFound(_) => "follow the fixes above".into(),
            Self::Output(_) => "check the file or program that receives the output".into(),
        }
    }
}

fn login_code(error: &LoginError) -> &'static str {
    match error {
        LoginError::CliMissing => "github_cli_missing",
        LoginError::NotLoggedIn => "not_logged_in",
        LoginError::CliFailed(_) => "github_cli_failed",
    }
}

pub fn login_fix(error: &LoginError) -> Fix {
    match error {
        LoginError::NotLoggedIn => Fix::text("run: gh auth login, or set GH_TOKEN")
            .with_commands(["gh auth login".to_owned()]),
        LoginError::CliMissing | LoginError::CliFailed(_) => {
            Fix::text("install the GitHub CLI and run: gh auth login, or set GH_TOKEN")
        }
    }
    .after_asking()
}

fn check_with_doctor(text: impl Into<String>) -> Fix {
    Fix::text(text).with_commands(["runnerpad doctor".to_owned()])
}

fn register_fix(error: &RegisterError) -> Fix {
    match error {
        RegisterError::Exists(_) => Fix::text("see your runners with: runnerpad list")
            .with_commands(["runnerpad list".to_owned()]),
        RegisterError::Refused { library_script, .. } if cfg!(target_os = "linux") => {
            Fix::text(format!(
                "if it reports missing dependencies, run: sudo '{}' and try again; \
                 it does not work with OpenSSL 4 yet, which Fedora 45 uses",
                library_script.display()
            ))
            .after_asking()
        }
        _ => check_with_doctor(
            "fix the problem and run the same command again, \
             or check your runners with: runnerpad doctor",
        ),
    }
}

fn number(instance: Option<u32>) -> String {
    instance.map_or_else(String::new, |instance| format!(" #{instance}"))
}
