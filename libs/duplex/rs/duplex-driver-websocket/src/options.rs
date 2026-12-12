const MEBIBYTE: usize = 1024 * 1024;

#[derive(Debug, Clone)]
pub struct WebSocketOptions {
    pub path: String,
    pub allow_origin: Option<String>,
    pub max_batch: usize,
    pub max_pending_bytes: usize,
}

impl Default for WebSocketOptions {
    fn default() -> Self {
        Self {
            path: "/duplex".to_owned(),
            allow_origin: None,
            max_batch: 16 * MEBIBYTE,
            max_pending_bytes: 16 * MEBIBYTE,
        }
    }
}

impl WebSocketOptions {
    pub(crate) fn allows_origin(&self, origin: Option<&str>, host: Option<&str>) -> bool {
        let Some(origin) = origin else {
            return true;
        };

        match self.allow_origin.as_deref() {
            Some("*") => true,
            Some(allowed_origin) => origin == allowed_origin,
            None => host.is_some_and(|host| {
                origin
                    .split_once("://")
                    .is_some_and(|(_, authority)| authority == host)
            }),
        }
    }
}

#[cfg(test)]
#[path = "tests/options.rs"]
mod tests;
