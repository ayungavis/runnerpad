use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fix {
    #[serde(rename = "fix")]
    pub text: String,
    pub commands: Vec<String>,
    pub ask_user_first: bool,
}

impl Fix {
    #[must_use]
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            commands: Vec::new(),
            ask_user_first: false,
        }
    }

    #[must_use]
    pub fn run(command: impl Into<String>) -> Self {
        let command = command.into();
        Self::text(command.clone()).with_commands([command])
    }

    #[must_use]
    pub fn with_commands(mut self, commands: impl IntoIterator<Item = String>) -> Self {
        self.commands = commands.into_iter().collect();
        self
    }

    #[must_use]
    pub fn after_asking(mut self) -> Self {
        self.ask_user_first = true;
        self
    }
}

impl From<&str> for Fix {
    fn from(text: &str) -> Self {
        Self::text(text)
    }
}

impl From<String> for Fix {
    fn from(text: String) -> Self {
        Self::text(text)
    }
}
