#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacArm64,
    MacX64,
}

impl Platform {
    #[must_use]
    pub fn archive_name(self, version: &str) -> String {
        let build = match self {
            Self::MacArm64 => "osx-arm64",
            Self::MacX64 => "osx-x64",
        };
        format!("actions-runner-{build}-{version}.tar.gz")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_build_for_each_mac() {
        assert_eq!(
            Platform::MacArm64.archive_name("2.339.1"),
            "actions-runner-osx-arm64-2.339.1.tar.gz"
        );
        assert_eq!(
            Platform::MacX64.archive_name("2.339.1"),
            "actions-runner-osx-x64-2.339.1.tar.gz"
        );
    }
}
