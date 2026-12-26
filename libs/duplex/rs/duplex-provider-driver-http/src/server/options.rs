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
    /// Bytes available for replay, including sequence and length prefixes. The
    /// planner can combine several messages into a single record. A record
    /// larger than this limit ends the session with `Overload`.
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

impl HttpOptions {
    pub(crate) fn validate(&self) -> std::io::Result<()> {
        if !self.path.starts_with('/')
            || self.path.contains(['?', '#'])
            || self.path.parse::<hyper::Uri>().is_err()
            || self.heartbeat.is_zero()
            || self
                .allow_origin
                .as_ref()
                .is_some_and(|origin| hyper::header::HeaderValue::from_str(origin).is_err())
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid HTTP path, heartbeat, or origin",
            ));
        }

        Ok(())
    }
}
