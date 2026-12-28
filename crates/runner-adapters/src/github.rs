use std::{
    io::{self, Read},
    time::Duration,
};

use runner::{GitHub, GitHubError, Platform, RegisteredRunner, RepoName};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, de::DeserializeOwned};
use ureq::{
    Agent, Body, RequestBuilder,
    config::RedirectAuthHeaders,
    http::{Response, Uri, uri::Scheme},
};

const PAGE_SIZE: usize = 100;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);

use crate::AppError;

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

#[derive(Deserialize)]
struct Registration {
    token: SecretString,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AppRelease {
    pub version: String,
    pub file: String,
    pub url: String,
    pub digest: String,
}

impl GitHubApi {
    pub fn new(url: &str, token: SecretString) -> Result<Self, InvalidApiUrl> {
        if !is_secure(url) {
            return Err(InvalidApiUrl);
        }
        let agent = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .redirect_auth_headers(RedirectAuthHeaders::SameHost)
            .user_agent("runnerpad")
            .build()
            .new_agent();
        Ok(Self {
            agent,
            url: url.trim_end_matches('/').to_owned(),
            token,
        })
    }

    pub fn latest_app(&self, platform: Platform) -> Result<AppRelease, AppError> {
        let release: Release = self.get("/repos/actions/runner/releases/latest")?;
        let version = release.tag_name.trim_start_matches('v').to_owned();
        let is_number = version
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
        if !is_number {
            return Err(AppError::UnexpectedVersion(version));
        }
        let file = platform.archive_name(&version);
        let asset = release
            .assets
            .into_iter()
            .find(|asset| asset.name == file)
            .ok_or_else(|| GitHubError::Unavailable(format!("no {file} in the release")))?;
        let digest = asset
            .digest
            .ok_or_else(|| AppError::NoChecksum(file.clone()))?;
        Ok(AppRelease {
            version,
            file,
            url: asset.browser_download_url,
            digest,
        })
    }

    pub(crate) fn download(&self, url: &str) -> io::Result<impl Read + use<>> {
        if !is_secure(url) {
            return Err(io::Error::other("the download address must use https"));
        }
        let response = self
            .agent
            .get(url)
            .config()
            .timeout_global(Some(DOWNLOAD_TIMEOUT))
            .build()
            .call()
            .map_err(ureq::Error::into_io)?;
        Ok(response.into_body().into_reader())
    }

    pub fn registration_token(&self, repo: &RepoName) -> Result<SecretString, GitHubError> {
        self.runner_token(repo, "registration-token")
    }

    pub fn removal_token(&self, repo: &RepoName) -> Result<SecretString, GitHubError> {
        self.runner_token(repo, "remove-token")
    }

    fn runner_token(&self, repo: &RepoName, kind: &str) -> Result<SecretString, GitHubError> {
        let path = format!("/repos/{repo}/actions/runners/{kind}");
        let response = self
            .authorized(self.agent.post(format!("{}{path}", self.url)))
            .send_empty();
        read_json(response).map(|registration: Registration| registration.token)
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, GitHubError> {
        read_json(
            self.authorized(self.agent.get(format!("{}{path}", self.url)))
                .call(),
        )
    }

    fn authorized<B>(&self, request: RequestBuilder<B>) -> RequestBuilder<B> {
        request
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header(
                "Authorization",
                format!("Bearer {}", self.token.expose_secret()),
            )
    }
}

fn read_json<T: DeserializeOwned>(
    response: Result<Response<Body>, ureq::Error>,
) -> Result<T, GitHubError> {
    response
        .and_then(|mut response| response.body_mut().read_json())
        .map_err(|error| match error {
            ureq::Error::StatusCode(401) => GitHubError::Unauthorized,
            ureq::Error::StatusCode(403 | 404) => GitHubError::NoAccess,
            other => GitHubError::Unavailable(other.to_string()),
        })
}

fn is_secure(url: &str) -> bool {
    url.parse::<Uri>().is_ok_and(|uri| {
        uri.scheme() == Some(&Scheme::HTTPS)
            || matches!(uri.host(), Some("127.0.0.1" | "localhost"))
    })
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
