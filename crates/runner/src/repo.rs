use std::fmt;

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
    fn labels_jobs_with_the_lowercase_repo_name() {
        assert_eq!(RepoName::parse("Me/My-App").unwrap().label(), "my-app");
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
