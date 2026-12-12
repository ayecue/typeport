use std::io::{BufRead, IsTerminal, Write};

use typedef_schema::MigrationQuestion;

use crate::CommandError;

const CONFIRMATION_FLAG: &str = "--confirmed";

/// `confirm` accepts `y` on a terminal; other contexts require `--confirmed`.
#[derive(Debug, Clone, Copy)]
pub struct Confirmation {
    skip_confirmation: bool,
}

impl Confirmation {
    #[must_use]
    pub fn new(skip_confirmation: bool) -> Self {
        Self { skip_confirmation }
    }

    pub fn confirm(self, question: &str) -> Result<bool, CommandError> {
        if self.skip_confirmation {
            return Ok(true);
        }

        let stdin = std::io::stdin();

        if !stdin.is_terminal() {
            return Err(CommandError::new(format!(
                "{question} Without a terminal, run the command again with `{CONFIRMATION_FLAG}`."
            )));
        }

        let line = Self::read_line(&format!("{question} [y/N] "))?;

        Ok(matches!(line.trim(), "y" | "Y" | "yes"))
    }

    /// Questions go to the terminal without `--confirmed`; otherwise the response file covers them.
    #[must_use]
    pub fn is_interactive(self) -> bool {
        !self.skip_confirmation && std::io::stdin().is_terminal()
    }

    pub fn query(self, question: &MigrationQuestion) -> Result<String, CommandError> {
        let line = Self::read_line(&format!(
            "{}\n  {}\n> ",
            question.text,
            question.options.join(" / ")
        ))?;

        Ok(line.trim().to_owned())
    }

    fn read_line(prompt: &str) -> Result<String, CommandError> {
        print!("{prompt}");
        std::io::stdout()
            .flush()
            .map_err(|error| CommandError::new(error.to_string()))?;

        let mut line = String::new();

        std::io::stdin()
            .lock()
            .read_line(&mut line)
            .map_err(|error| CommandError::new(error.to_string()))?;

        Ok(line)
    }
}
