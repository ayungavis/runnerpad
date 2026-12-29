use std::{cell::RefCell, collections::BTreeMap};

use crate::{GitHub, GitHubError, RegisteredRunner, RepoName};

type Runners = Result<Vec<RegisteredRunner>, GitHubError>;

#[derive(Debug)]
pub struct OncePerRepo<'a, G> {
    github: &'a G,
    runners: RefCell<BTreeMap<RepoName, Runners>>,
}

impl<'a, G: GitHub> OncePerRepo<'a, G> {
    #[must_use]
    pub fn new(github: &'a G) -> Self {
        Self {
            github,
            runners: RefCell::default(),
        }
    }
}

impl<G: GitHub> GitHub for OncePerRepo<'_, G> {
    fn runners(&self, repo: &RepoName) -> Runners {
        self.runners
            .borrow_mut()
            .entry(repo.clone())
            .or_insert_with(|| self.github.runners(repo))
            .clone()
    }

    fn is_private(&self, repo: &RepoName) -> Result<bool, GitHubError> {
        self.github.is_private(repo)
    }
}
