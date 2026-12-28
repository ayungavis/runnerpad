use std::time::Duration;

use runner::{GitHub, GitHubError, RegisteredRunner, RepoName};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, de::DeserializeOwned};
use ureq::{
    Agent,
    config::RedirectAuthHeaders,
    http::{Uri, uri::Scheme},
};

const PAGE_SIZE: usize = 100;

#[derive(Debug, thiserror::Error)]
#[error("the GitHub API address must use https")]
pub struct InvalidApiUrl;

#[derive(Debug)]
pub struct GitHubApi {
    agent: Agent,
    url: String,
    token: SecretString,
}

#[derive(Deserialize)]
struct RunnerPage {
    runners: Vec<RunnerEntry>,
}

#[derive(Deserialize)]
struct RunnerEntry {
    name: String,
    status: String,
    busy: bool,
    labels: Vec<Label>,
}

#[derive(Deserialize)]
struct Label {
    name: String,
}

#[derive(Deserialize)]
struct Repo {
    private: bool,
}

impl GitHubApi {
    pub fn new(url: &str, token: SecretString) -> Result<Self, InvalidApiUrl> {
        let uri: Uri = url.parse().map_err(|_| InvalidApiUrl)?;
        let is_local = matches!(uri.host(), Some("127.0.0.1" | "localhost"));
        if uri.scheme() != Some(&Scheme::HTTPS) && !is_local {
            return Err(InvalidApiUrl);
        }
        let agent = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .redirect_auth_headers(RedirectAuthHeaders::SameHost)
            .user_agent("actions-runners")
            .build()
            .new_agent();
        Ok(Self {
            agent,
            url: url.trim_end_matches('/').to_owned(),
            token,
        })
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, GitHubError> {
        self.agent
            .get(format!("{}{path}", self.url))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header(
                "Authorization",
                format!("Bearer {}", self.token.expose_secret()),
            )
            .call()
            .and_then(|mut response| response.body_mut().read_json())
            .map_err(|error| match error {
                ureq::Error::StatusCode(401) => GitHubError::Unauthorized,
                ureq::Error::StatusCode(403 | 404) => GitHubError::NoAccess,
                other => GitHubError::Unavailable(other.to_string()),
            })
    }
}

impl GitHub for GitHubApi {
    fn runners(&self, repo: &RepoName) -> Result<Vec<RegisteredRunner>, GitHubError> {
        let mut runners = Vec::new();
        for page in 1.. {
            let found: RunnerPage = self.get(&format!(
                "/repos/{repo}/actions/runners?per_page={PAGE_SIZE}&page={page}"
            ))?;
            let is_last = found.runners.len() < PAGE_SIZE;
            runners.extend(found.runners.into_iter().map(|entry| RegisteredRunner {
                name: entry.name,
                online: entry.status == "online",
                busy: entry.busy,
                labels: entry.labels.into_iter().map(|label| label.name).collect(),
            }));
            if is_last {
                break;
            }
        }
        Ok(runners)
    }

    fn is_private(&self, repo: &RepoName) -> Result<bool, GitHubError> {
        self.get(&format!("/repos/{repo}"))
            .map(|repo: Repo| repo.private)
    }
}
