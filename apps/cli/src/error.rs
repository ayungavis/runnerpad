use std::{io, path::PathBuf};

use miette::Diagnostic;
use runner::{GitHubError, RepoName};
use runner_adapters::{
    AppError, InvalidApiUrl, LockError, LoginError, RegisterError, ServiceError, StoreError,
};

pub const ROOT_HELP: &str =
    "use a normal user without sudo; on a server, create a separate user for runners";
pub const SYSTEMD_HELP: &str = "log in as this user over SSH or at the console, then try again; \
     in a container, use: runnerpad run OWNER/REPO";
pub const LOGIN_HELP: &str = "install the GitHub CLI and run: gh auth login, or set GH_TOKEN";

const NOT_CLEANED_HELP: &str = if cfg!(windows) {
    "read the warnings above, close programs that use those files and try again, \
     then check with: runnerpad doctor"
} else {
    "read the warnings above; files that a container made may need sudo to delete, \
     then check with: runnerpad doctor"
};

#[derive(Debug, thiserror::Error, Diagnostic)]
pub enum CliError {
    #[error("no home folder found")]
    #[diagnostic(
        code(runnerpad::no_home),
        help("set RUNNERPAD_HOME to a folder for the runners")
    )]
    NoHome,
    #[error(transparent)]
    #[diagnostic(code(runnerpad::login), help("{}", LOGIN_HELP))]
    Login(#[from] LoginError),
    #[error(transparent)]
    #[diagnostic(code(runnerpad::api_url), help("check GITHUB_API_URL"))]
    ApiUrl(#[from] InvalidApiUrl),
    #[error(transparent)]
    #[diagnostic(code(runnerpad::store), help("check that you can read RUNNERPAD_HOME"))]
    Store(#[from] StoreError),
    #[error(transparent)]
    #[diagnostic(
        code(runnerpad::app),
        help("check your connection and free disk space, then run: runnerpad update")
    )]
    App(#[from] AppError),
    #[error(transparent)]
    #[diagnostic(code(runnerpad::lock), help("{}", lock_help(_0)))]
    Lock(#[from] LockError),
    #[error(transparent)]
    #[diagnostic(
        code(runnerpad::github),
        help("check your connection, your login and your access to the repo")
    )]
    GitHub(#[from] GitHubError),
    #[error(transparent)]
    #[diagnostic(code(runnerpad::register), help("{}", register_help(_0)))]
    Register(#[from] RegisterError),
    #[error("{0} is public, so a stranger's pull request could run code on this machine")]
    #[diagnostic(
        code(runnerpad::public_repo),
        help("make the repo private, or accept the risk with --allow-public")
    )]
    PublicRepo(RepoName),
    #[error("there is no runner for {repo}{}", number(*instance))]
    #[diagnostic(
        code(runnerpad::no_runner),
        help("see your runners with: runnerpad list, or add one with: runnerpad add {repo}")
    )]
    NoRunner {
        repo: RepoName,
        instance: Option<u32>,
    },
    #[error("{repo} has {count} runners: {instances}")]
    #[diagnostic(
        code(runnerpad::several_runners),
        help("choose one with --instance NUMBER{other_choice}")
    )]
    SeveralRunners {
        repo: RepoName,
        count: usize,
        instances: String,
        other_choice: &'static str,
    },
    #[error(transparent)]
    #[diagnostic(code(runnerpad::service), help("{}", service_help(_0)))]
    Service(#[from] ServiceError),
    #[error("the runner for {runner} did not stay running")]
    #[diagnostic(
        code(runnerpad::not_running),
        help("read the newest log in {}, then check with: runnerpad doctor", logs.display())
    )]
    NotRunning { runner: String, logs: PathBuf },
    #[error("the runner for {0} is running a job")]
    #[diagnostic(
        code(runnerpad::busy),
        help("wait for the job to finish, or cancel it on GitHub, then try again")
    )]
    Busy(String),
    #[error("could not get permission from GitHub to remove the runner for {repo}")]
    #[diagnostic(
        code(runnerpad::removal_refused),
        help("if the repo is gone or you lost access, use: runnerpad remove {arguments} --local")
    )]
    RemovalRefused {
        repo: RepoName,
        arguments: String,
        source: GitHubError,
    },
    #[error("no GitHub repo found in this folder")]
    #[diagnostic(
        code(runnerpad::no_repo),
        help("run this inside a clone of a GitHub repo, or use: runnerpad up OWNER/REPO")
    )]
    NoRepo,
    #[error("the runner for {runner} is no longer registered on GitHub")]
    #[diagnostic(code(runnerpad::lost_registration), help("{fix}"))]
    LostRegistration { runner: String, fix: String },
    #[error("the runner for {runner} did not come online in time")]
    #[diagnostic(
        code(runnerpad::not_online),
        help("check with: runnerpad doctor, or read the newest log in {}", logs.display())
    )]
    NotOnline { runner: String, logs: PathBuf },
    #[error("could not clean {path}: {source}")]
    #[diagnostic(code(runnerpad::clean))]
    Clean { path: PathBuf, source: io::Error },
    #[error("runners not cleaned: {0}")]
    #[diagnostic(code(runnerpad::not_cleaned), help("{}", NOT_CLEANED_HELP))]
    NotCleaned(usize),
    #[error("GitHub's runner app does not run as root")]
    #[diagnostic(code(runnerpad::root), help("{}", ROOT_HELP))]
    Root,
    #[error("runnerpad does not support this system")]
    #[diagnostic(
        code(runnerpad::unsupported),
        help("use a Mac, Linux or Windows on an x64 or ARM64 processor")
    )]
    Unsupported,
    #[error("problems found: {0}")]
    #[diagnostic(code(runnerpad::problems_found))]
    ProblemsFound(usize),
    #[error("could not write the output")]
    #[diagnostic(code(runnerpad::output))]
    Output(#[from] io::Error),
}

fn number(instance: Option<u32>) -> String {
    instance.map_or_else(String::new, |instance| format!(" #{instance}"))
}

fn register_help(error: &RegisterError) -> String {
    match error {
        RegisterError::Refused { library_script } if cfg!(target_os = "linux") => format!(
            "if it reports missing dependencies, run: sudo '{}' and try again; \
             it does not work with OpenSSL 4 yet, which Fedora 45 uses",
            library_script.display()
        ),
        _ => "fix the problem and run the same command again, \
              or check your runners with: runnerpad doctor"
            .to_owned(),
    }
}

fn service_help(error: &ServiceError) -> &'static str {
    match error {
        ServiceError::NoSystemd => SYSTEMD_HELP,
        _ => "read the messages above, then check with: runnerpad doctor",
    }
}

fn lock_help(error: &LockError) -> &'static str {
    match error {
        LockError::Busy => "wait for the other command to finish, then try again",
        LockError::Failed(_) => {
            "check that you can write to RUNNERPAD_HOME, or to ~/.runnerpad if it is not set"
        }
    }
}
