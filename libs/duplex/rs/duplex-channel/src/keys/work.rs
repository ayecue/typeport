use slotmap::{Key, KeyData};

use super::{EntryId, NotificationId, WorkToken};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Work {
    Message(EntryId),
    Notification(NotificationId),
    Settlement(EntryId),
    Close(u64),
}

const _: () = assert!(size_of::<WorkToken>() == 16);

impl Work {
    const CLOSE: u8 = 3;
    const MESSAGE: u8 = 0;
    const NOTIFICATION: u8 = 1;
    const SETTLEMENT: u8 = 2;

    pub(crate) fn into_token(self) -> WorkToken {
        match self {
            Self::Message(id) => WorkToken::new(Self::MESSAGE, id.data().as_ffi(), true),
            Self::Notification(id) => WorkToken::new(Self::NOTIFICATION, id.data().as_ffi(), false),
            Self::Settlement(id) => WorkToken::new(Self::SETTLEMENT, id.data().as_ffi(), false),
            Self::Close(token) => WorkToken::new(Self::CLOSE, token, false),
        }
    }

    pub(crate) fn from_token(token: WorkToken) -> Self {
        let (tag, key) = token.parts();

        match tag {
            Self::MESSAGE => Self::Message(KeyData::from_ffi(key).into()),
            Self::NOTIFICATION => Self::Notification(KeyData::from_ffi(key).into()),
            Self::SETTLEMENT => Self::Settlement(KeyData::from_ffi(key).into()),
            Self::CLOSE => Self::Close(key),
            _ => unreachable!("invalid channel work tag"),
        }
    }
}
