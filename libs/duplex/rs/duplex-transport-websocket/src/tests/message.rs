use super::{DEFAULT_MAX_BATCH, MessageLimits};

#[test]
fn should_apply_max_batch_to_tungstenite_message_and_frame_limits_not_pending_bytes() {
    let limits = MessageLimits::new(4_096, 999_999);
    let config = limits.create_websocket_config();

    assert_eq!(config.max_message_size, Some(4_096));
    assert_eq!(config.max_frame_size, Some(4_096));

    let default_config = MessageLimits::default().create_websocket_config();

    assert_eq!(default_config.max_message_size, Some(DEFAULT_MAX_BATCH));
    assert_eq!(default_config.max_frame_size, Some(DEFAULT_MAX_BATCH));
}
