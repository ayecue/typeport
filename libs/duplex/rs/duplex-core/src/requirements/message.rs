use typedef_core::Validation;

use crate::MessageSegment;

#[doc(hidden)]
#[derive(Debug)]
pub struct MessageRequirementTable {
    pub limit: u32,
    pub message_item_size: Option<u32>,
    pub response_item_size: Option<u32>,
    pub message_items: Validation,
    pub response_items: Validation,
    pub message_item: Validation,
    pub message_end: Validation,
    pub response_start: Validation,
    pub response_item: Validation,
    pub response_end: Validation,
    pub failure: Validation,
}

impl MessageRequirementTable {
    pub const DEFAULT_LIMIT: u32 = 64 * 1024;
    pub const NONE: Self = Self {
        limit: Self::DEFAULT_LIMIT,
        message_item_size: None,
        response_item_size: None,
        message_items: Validation::Any,
        response_items: Validation::Any,
        message_item: Validation::Any,
        message_end: Validation::Any,
        response_start: Validation::Any,
        response_item: Validation::Any,
        response_end: Validation::Any,
        failure: Validation::Any,
    };

    #[must_use]
    pub fn validation(&self, segment: MessageSegment) -> &Validation {
        match segment {
            MessageSegment::Message => &Validation::Any,
            MessageSegment::MessageItem => &self.message_item,
            MessageSegment::MessageEnd => &self.message_end,
            MessageSegment::ResponseStart => &self.response_start,
            MessageSegment::ResponseItem => &self.response_item,
            MessageSegment::ResponseEnd => &self.response_end,
            MessageSegment::Failure => &self.failure,
        }
    }

    pub fn find_items(&self, segment: MessageSegment) -> &Validation {
        match segment {
            MessageSegment::MessageItem => &self.message_items,
            MessageSegment::ResponseItem => &self.response_items,
            _ => &Validation::Any,
        }
    }
}
