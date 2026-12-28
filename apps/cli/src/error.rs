use std::io;

use miette::Diagnostic;
use runner_adapters::{InvalidApiUrl, LoginError, StoreError};

pub const LOGIN_HELP: &str = "install the GitHub CLI and run: gh auth login, or set GH_TOKEN";

#[derive(Debug, thiserror::Error, Diagnostic)]
pub enum CliError {
    #[error("no home folder found")]
    #[diagnostic(
        code(runner::no_home),
        help("set RUNNER_HOME to a folder for the runners")
    )]
    NoHome,
    #[error(transparent)]
    #[diagnostic(code(runner::login), help("{}", LOGIN_HELP))]
    Login(#[from] LoginError),
    #[error(transparent)]
    #[diagnostic(code(runner::api_url), help("check GITHUB_API_URL"))]
    ApiUrl(#[from] InvalidApiUrl),
    #[error(transparent)]
    #[diagnostic(code(runner::store), help("check that you can read RUNNER_HOME"))]
    Store(#[from] StoreError),
    #[error("problems found: {0}")]
    #[diagnostic(code(runner::problems_found))]
    ProblemsFound(usize),
    #[error("could not write the output")]
    #[diagnostic(code(runner::output))]
    Output(#[from] io::Error),
}
