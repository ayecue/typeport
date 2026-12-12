use std::time::Duration;

const MEBIBYTE: usize = 1024 * 1024;

#[derive(Debug, Clone)]
pub struct HttpOptions {
    pub path: String,
    pub poll_timeout: Duration,
    pub idle_timeout: Duration,
    pub heartbeat: Duration,
    pub allow_origin: Option<String>,
    /// `None` uses the browser default.
    pub preflight_max_age: Option<Duration>,
    pub max_body: usize,
    pub max_backlog: usize,
    pub max_transports: usize,
}

impl Default for HttpOptions {
    fn default() -> Self {
        Self {
            path: "/duplex".to_owned(),
            poll_timeout: Duration::from_secs(25),
            idle_timeout: Duration::from_secs(60),
            heartbeat: Duration::from_secs(15),
            allow_origin: None,
            preflight_max_age: Some(Duration::from_secs(600)),
            max_body: 16 * MEBIBYTE,
            max_backlog: 16 * MEBIBYTE,
            max_transports: 4096,
        }
    }
}
