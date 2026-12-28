use std::io;

use miette::Diagnostic;
use runner_adapters::{InvalidApiUrl, LoginError, StoreError};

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
    #[error("problems found: {0}")]
    #[diagnostic(code(runnerpad::problems_found))]
    ProblemsFound(usize),
    #[error("could not write the output")]
    #[diagnostic(code(runnerpad::output))]
    Output(#[from] io::Error),
}
