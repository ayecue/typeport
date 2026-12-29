use std::any::Any;

pub struct PanicMessage;

impl PanicMessage {
    pub fn text(payload: &dyn Any) -> &str {
        if let Some(text) = payload.downcast_ref::<&str>() {
            text
        } else {
            payload
                .downcast_ref::<String>()
                .expect("a string panic payload")
        }
    }
}
