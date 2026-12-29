use std::fmt;

const MAX_RUNNER_NAME_LENGTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RepoName {
    owner: String,
    name: String,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("expected OWNER/REPO")]
pub struct InvalidRepoName;

impl RepoName {
    pub fn parse(input: &str) -> Result<Self, InvalidRepoName> {
        let (owner, name) = input.split_once('/').ok_or(InvalidRepoName)?;
        Self::new(owner, name)
    }

    pub fn from_remote(url: &str) -> Result<Self, InvalidRepoName> {
        let address = url.split_once("://").map_or(url, |(_, address)| address);
        let (host, path) = address.split_once([':', '/']).ok_or(InvalidRepoName)?;
        let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
        if !host.eq_ignore_ascii_case("github.com") {
            return Err(InvalidRepoName);
        }
        let path = path.trim_end_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        let path = path
            .split_once('/')
            .filter(|(port, rest)| port.parse::<u16>().is_ok() && rest.contains('/'))
            .map_or(path, |(_, path)| path);
        Self::parse(path)
    }

    pub fn from_folder(folder: &str) -> Result<Self, InvalidRepoName> {
        let (owner, name) = folder.split_once("__").ok_or(InvalidRepoName)?;
        Self::new(owner, name)
    }

    #[must_use]
    pub fn folder(&self) -> String {
        format!("{}__{}", self.owner, self.name)
    }

    #[must_use]
    pub fn label(&self) -> String {
        self.name.to_ascii_lowercase()
    }

    #[must_use]
    pub fn runner_name(&self, host: &str, instance: u32) -> String {
        let number = match instance {
            1 => String::new(),
            instance => format!("-{instance}"),
        };
        let name: String = format!("{host}-{}", self.label())
            .chars()
            .take(MAX_RUNNER_NAME_LENGTH - number.len())
            .collect();
        name + &number
    }

    fn new(owner: &str, name: &str) -> Result<Self, InvalidRepoName> {
        let is_owner = owner.starts_with(|c: char| c.is_ascii_alphanumeric())
            && owner
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
        let is_name = !matches!(name, "" | "." | "..")
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
        if is_owner && is_name {
            Ok(Self {
                owner: owner.to_owned(),
                name: name.to_owned(),
            })
        } else {
            Err(InvalidRepoName)
        }
    }
}

impl fmt::Display for RepoName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.name)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn accepts_github_repo_names() {
        for input in ["me/App", "my-org/a.b_c-d", "name_company/x", "me/.github"] {
            assert_eq!(RepoName::parse(input).unwrap().to_string(), input);
        }
    }

    #[test]
    fn rejects_anything_that_is_not_owner_and_repo() {
        for input in [
            "", "app", "/", "me/", "/app", "a/b/c", "me/.", "me/..", "../app", "me/a b", "me/a\"b",
            "me/a+2", "me/a\n", "-me/app",
        ] {
            assert_eq!(RepoName::parse(input), Err(InvalidRepoName), "{input:?}");
        }
    }

    #[test]
    fn uses_the_existing_folder_layout() {
        assert_eq!(RepoName::parse("me/App").unwrap().folder(), "me__App");
        assert_eq!(
            RepoName::from_folder("me___x").unwrap().to_string(),
            "me/_x"
        );
        assert_eq!(RepoName::from_folder("notes"), Err(InvalidRepoName));
    }

    #[test]
    fn reads_the_repo_from_a_github_remote() {
        for url in [
            "https://github.com/me/App.git",
            "https://github.com/me/App",
            "https://github.com/me/App/",
            "https://someone@github.com/me/App.git",
            "https://GitHub.com/me/App",
            "git@github.com:me/App.git",
            "ssh://git@github.com/me/App.git",
            "ssh://git@github.com:22/me/App.git",
        ] {
            let repo = RepoName::from_remote(url).map(|repo| repo.to_string());
            assert_eq!(repo.as_deref(), Ok("me/App"), "{url}");
        }
    }

    #[test]
    fn does_not_mistake_a_numeric_owner_for_a_port() {
        let repo = RepoName::from_remote("https://github.com/123/App").unwrap();
        assert_eq!(repo.to_string(), "123/App");
    }

    #[test]
    fn ignores_remotes_outside_github() {
        for url in [
            "https://gitlab.com/me/App.git",
            "https://github.com.evil.com/me/App",
            "https://evil.com/github.com/me/App",
            "git@evil.com:github.com/App",
            "/Users/me/App",
            "https://github.com/me",
            "",
        ] {
            assert_eq!(RepoName::from_remote(url), Err(InvalidRepoName), "{url}");
        }
    }

    #[test]
    fn labels_jobs_with_the_lowercase_repo_name() {
        assert_eq!(RepoName::parse("Me/My-App").unwrap().label(), "my-app");
    }

    #[test]
    fn numbers_only_the_extra_runners() {
        let repo = RepoName::parse("me/App").unwrap();
        assert_eq!(repo.runner_name("mac", 1), "mac-app");
        assert_eq!(repo.runner_name("mac", 2), "mac-app-2");
    }

    #[test]
    fn keeps_the_number_when_a_name_is_too_long() {
        let repo = RepoName::parse("me/App").unwrap();
        let host = "h".repeat(80);
        assert_eq!(repo.runner_name(&host, 1), "h".repeat(64));
        assert_eq!(
            repo.runner_name(&host, 12),
            format!("{}-12", "h".repeat(61))
        );
    }

    proptest! {
        #[test]
        fn every_repo_survives_its_folder_name(
            owner in "[A-Za-z0-9](-?[A-Za-z0-9]){0,10}",
            name in "[A-Za-z0-9_-][A-Za-z0-9._-]{0,20}",
        ) {
            let repo = RepoName::parse(&format!("{owner}/{name}")).unwrap();
            prop_assert_eq!(RepoName::from_folder(&repo.folder()).unwrap(), repo);
        }

        #[test]
        fn folder_names_stay_inside_their_parent(input in ".*") {
            if let Ok(repo) = RepoName::parse(&input) {
                let folder = repo.folder();
                prop_assert!(!folder.contains(['/', '\\']) && !folder.starts_with('.'));
            }
        }
    }
}
