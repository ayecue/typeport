use std::ffi::{OsStr, OsString};

#[derive(Default)]
pub(super) struct Environment {
    is_clear: bool,
    allow_names: Vec<OsString>,
    remove_names: Vec<OsString>,
    variables: Vec<(OsString, OsString)>,
}

impl Environment {
    #[cfg(windows)]
    const INHERIT_NAMES: &[&str] = &["SystemRoot"];
    #[cfg(not(windows))]
    const INHERIT_NAMES: &[&str] = &[];

    pub(super) fn clear(&mut self) {
        self.is_clear = true;
    }

    pub(super) fn allow(&mut self, names: impl IntoIterator<Item = impl AsRef<OsStr>>) {
        self.is_clear = true;
        self.allow_names
            .extend(names.into_iter().map(|name| name.as_ref().to_owned()));
    }

    pub(super) fn remove(&mut self, names: impl IntoIterator<Item = impl AsRef<OsStr>>) {
        self.remove_names
            .extend(names.into_iter().map(|name| name.as_ref().to_owned()));
    }

    pub(super) fn set(&mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) {
        self.variables
            .push((name.as_ref().to_owned(), value.as_ref().to_owned()));
    }

    pub(super) fn apply(&self, command: &mut tokio::process::Command) {
        if self.is_clear {
            command.env_clear();
            for name in Self::INHERIT_NAMES
                .iter()
                .map(OsStr::new)
                .chain(self.allow_names.iter().map(OsString::as_os_str))
            {
                if let Some(value) = std::env::var_os(name) {
                    command.env(name, value);
                }
            }
        }

        for name in &self.remove_names {
            command.env_remove(name);
        }

        for (name, value) in &self.variables {
            command.env(name, value);
        }
    }
}
