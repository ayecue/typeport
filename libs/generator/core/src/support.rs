use duplex_protocol::Role;

/// The folder level rejects targets that exceed these capabilities.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Support {
    pub codecs: Vec<&'static str>,
    /// The roles protocol targets may set; every protocol target sets one.
    pub roles: Vec<Role>,
    pub migrations: bool,
}
