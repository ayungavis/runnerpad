use std::{io, path::PathBuf};

use miette::Diagnostic;
use runner::{GitHubError, RepoName};
use runner_adapters::{
    AppError, InvalidApiUrl, LockError, LoginError, RegisterError, ServiceError, StoreError,
};

pub const LOGIN_HELP: &str = "install the GitHub CLI and run: gh auth login, or set GH_TOKEN";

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
    #[diagnostic(
        code(runnerpad::lock),
        help("wait for the other command to finish, then try again")
    )]
    Lock(#[from] LockError),
    #[error(transparent)]
    #[diagnostic(
        code(runnerpad::github),
        help("check your connection, your login and your access to the repo")
    )]
    GitHub(#[from] GitHubError),
    #[error(transparent)]
    #[diagnostic(
        code(runnerpad::register),
        help(
            "fix the problem and run the same command again, or check your runners with: runnerpad doctor"
        )
    )]
    Register(#[from] RegisterError),
    #[error("{0} is public, so a stranger's pull request could run code on this machine")]
    #[diagnostic(
        code(runnerpad::public_repo),
        help("make the repo private, or accept the risk with --allow-public")
    )]
    PublicRepo(RepoName),
    #[error("there is no runner for {0}")]
    #[diagnostic(
        code(runnerpad::no_runner),
        help("see your runners with: runnerpad list, or add one with: runnerpad add {0}")
    )]
    NoRunner(RepoName),
    #[error(transparent)]
    #[diagnostic(
        code(runnerpad::service),
        help("read the messages above, then check with: runnerpad doctor")
    )]
    Service(#[from] ServiceError),
    #[error("the runner for {repo} did not stay running")]
    #[diagnostic(
        code(runnerpad::not_running),
        help("read the newest log in {}, then check with: runnerpad doctor", logs.display())
    )]
    NotRunning { repo: RepoName, logs: PathBuf },
    #[error("no GitHub repo found in this folder")]
    #[diagnostic(
        code(runnerpad::no_repo),
        help("run this inside a clone of a GitHub repo, or use: runnerpad up OWNER/REPO")
    )]
    NoRepo,
    #[error("the runner for {0} is no longer registered on GitHub")]
    #[diagnostic(
        code(runnerpad::lost_registration),
        help("runnerpad remove {0} --local (this deletes its checkouts), then: runnerpad up {0}")
    )]
    LostRegistration(RepoName),
    #[error("the runner for {repo} did not come online in time")]
    #[diagnostic(
        code(runnerpad::not_online),
        help("check with: runnerpad doctor, or read the newest log in {}", logs.display())
    )]
    NotOnline { repo: RepoName, logs: PathBuf },
    #[error("runnerpad does not support this system yet")]
    #[diagnostic(code(runnerpad::unsupported), help("use a Mac"))]
    Unsupported,
    #[error("problems found: {0}")]
    #[diagnostic(code(runnerpad::problems_found))]
    ProblemsFound(usize),
    #[error("could not write the output")]
    #[diagnostic(code(runnerpad::output))]
    Output(#[from] io::Error),
}
