use super::VersionStatus;

#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionInfo {
    pub fingerprint: u32,
    pub status: VersionStatus,
}
