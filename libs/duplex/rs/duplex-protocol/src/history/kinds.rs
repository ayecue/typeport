use typedef_schema::EntryKind;

pub const CORE: EntryKind = EntryKind(16);
pub const PROTOCOL: EntryKind = EntryKind(17);
pub const PROTOCOL_SETTINGS: EntryKind = EntryKind(18);
pub const HANDSHAKE: EntryKind = EntryKind(19);
pub const PEER: EntryKind = EntryKind(20);
pub const MESSAGE: EntryKind = EntryKind(21);
pub const MESSAGE_SETTINGS: EntryKind = EntryKind(22);
pub const STREAM: EntryKind = EntryKind(23);

pub const SETTINGS: [EntryKind; 4] = [CORE, PROTOCOL_SETTINGS, PEER, MESSAGE_SETTINGS];
