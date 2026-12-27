/// Decides which browser pages can connect. Requests without an `Origin` header always pass.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum OriginPolicy {
    /// The authority of `Origin` must equal the `Host` header.
    #[default]
    SameHost,
    Exact(String),
    Any,
}

impl OriginPolicy {
    pub fn allows(&self, origin: Option<&str>, host: Option<&str>) -> bool {
        let Some(origin) = origin else {
            return true;
        };

        match self {
            Self::Any => true,
            Self::Exact(allowed_origin) => origin == allowed_origin,
            Self::SameHost => host.is_some_and(|host| {
                origin
                    .split_once("://")
                    .is_some_and(|(_, authority)| authority == host)
            }),
        }
    }
}

#[cfg(test)]
#[path = "tests/origin.rs"]
mod tests;
