#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryStatus {
    Stored,
    Replaced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryError {
    Unavailable,
    Overload,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    Accepted,
    Blocked,
    Full,
}
