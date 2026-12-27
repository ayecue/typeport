use http::Uri;

use crate::Mode;

#[derive(Debug, Clone)]
pub struct HttpOptions {
    pub url: String,
    /// Includes the length prefix.
    pub max_post_bytes: usize,
    /// Maximum binary record size including its sequence, or decoded SSE batch size.
    pub max_record_bytes: usize,
    #[cfg(not(target_arch = "wasm32"))]
    pub additional_roots: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OptionsError {
    #[error("expected an absolute HTTP(S) URL without credentials or fragment")]
    InvalidUrl,
    #[error("HTTP size limits must be positive")]
    InvalidLimit,
    #[error("invalid TLS root certificate or configuration")]
    InvalidTls,
    #[error("Fetch is unavailable in this JavaScript host")]
    FetchUnavailable,
}

impl HttpOptions {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            max_post_bytes: 16 * 1024 * 1024,
            max_record_bytes: 16 * 1024 * 1024,
            #[cfg(not(target_arch = "wasm32"))]
            additional_roots: Vec::new(),
        }
    }

    pub(crate) fn urls(&self, mode: Mode) -> Result<(Uri, Uri), OptionsError> {
        if self.max_post_bytes == 0 || self.max_record_bytes == 0 {
            return Err(OptionsError::InvalidLimit);
        }

        let url = self
            .url
            .parse::<Uri>()
            .map_err(|_| OptionsError::InvalidUrl)?;
        let authority = url.authority().ok_or(OptionsError::InvalidUrl)?.as_str();

        if !matches!(url.scheme_str(), Some("http" | "https"))
            || url.host().is_none_or(str::is_empty)
            || authority.contains('@')
            || (authority
                .rsplit_once(':')
                .is_some_and(|(_, port)| !port.contains(']'))
                && url.port_u16().is_none())
            || self.url.contains(['#', '\\'])
        {
            return Err(OptionsError::InvalidUrl);
        }

        if mode == Mode::LongPoll {
            return Ok((url.clone(), url));
        }

        let mut path = format!("{}{}", url.path().trim_end_matches('/'), mode.suffix());

        if let Some(query) = url.query() {
            path.push('?');
            path.push_str(query);
        }

        let mut parts = url.clone().into_parts();

        parts.path_and_query = Some(path.parse().map_err(|_| OptionsError::InvalidUrl)?);

        Ok((
            url,
            Uri::from_parts(parts).map_err(|_| OptionsError::InvalidUrl)?,
        ))
    }
}

#[cfg(test)]
#[path = "tests/options.rs"]
mod tests;
