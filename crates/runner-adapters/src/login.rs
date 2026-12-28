use std::{env, io, process::Command};

use secrecy::SecretString;

#[derive(Debug, thiserror::Error)]
pub enum LoginError {
    #[error("GitHub CLI not found")]
    CliMissing,
    #[error("GitHub CLI is not logged in")]
    NotLoggedIn,
    #[error("could not run the GitHub CLI")]
    CliFailed(#[source] io::Error),
}

pub fn github_token() -> Result<SecretString, LoginError> {
    if let Some(token) = env::var("GH_TOKEN").ok().filter(|token| !token.is_empty()) {
        return Ok(token.into());
    }
    let output = match Command::new("gh").args(["auth", "token"]).output() {
        Ok(output) => output,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(LoginError::CliMissing);
        }
        Err(error) => return Err(LoginError::CliFailed(error)),
    };
    let token = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if output.status.success() && !token.is_empty() {
        Ok(token.into())
    } else {
        Err(LoginError::NotLoggedIn)
    }
}
