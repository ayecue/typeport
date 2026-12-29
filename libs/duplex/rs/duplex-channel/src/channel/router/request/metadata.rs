#[derive(Clone, Copy)]
pub(in crate::channel) enum StreamMode {
    No,
    Items { max_size: Option<u32> },
}

#[derive(Clone, Copy)]
pub(in crate::channel) struct MessageHandlerMeta {
    pub(in crate::channel) stream_mode: StreamMode,
    pub(in crate::channel) has_response: bool,
}
