use duplex_protocol::{MessagePlan, MessageSegment, StreamPlan};
use typecast_binary_layout_cs::BinaryStatementBuilder;
use typedef_cs::{CsCode, CsText, CsType};

use super::{DUPLEX, Payload, TASKS, TOKEN};
use crate::declarations::DeclarationBuilder;

pub(crate) struct Exchange<'p, 'd>(&'p MessagePlan<'d>);

impl<'p, 'd> Exchange<'p, 'd> {
    pub(crate) fn new(message: &'p MessagePlan<'d>) -> Self {
        Self(message)
    }

    pub(crate) fn write_payloads(&self, code: &mut CsCode, codec: &BinaryStatementBuilder<'_, '_>) {
        for segment in MessageSegment::ALL {
            if let Some(shape) = self.0.find_segment(segment) {
                Payload::write_codec(
                    code,
                    codec,
                    &self.0.message.name,
                    segment.to_pascal(),
                    shape,
                    self.0.find_segment_type(segment).expect("declared segment"),
                );
            }
        }
    }

    fn format_payload(&self, segment: MessageSegment) -> String {
        if self.0.find_segment(segment).is_none() {
            return "null".to_owned();
        }

        let codec = self.0.message.name.to_codec_class_name();

        format!("{codec}.{}Payload", segment.to_pascal())
    }

    fn format_stream(&self, stream: &StreamPlan<'_>, response: bool) -> String {
        let (start, item, end) = if response {
            (
                self.format_payload(MessageSegment::ResponseStart),
                MessageSegment::ResponseItem,
                MessageSegment::ResponseEnd,
            )
        } else {
            (
                "null".to_owned(),
                MessageSegment::MessageItem,
                MessageSegment::MessageEnd,
            )
        };

        format!(
            "new {DUPLEX}.StreamType(start: {start}, item: {}, end: {}, minItems: {}, maxItems: {}, itemSize: {})",
            self.format_payload(item),
            self.format_payload(end),
            stream.items.min,
            DeclarationBuilder::format_optional(stream.items.max),
            DeclarationBuilder::format_optional(stream.item_size),
        )
    }

    pub(crate) fn format_descriptor(&self) -> String {
        if !self.0.has_response() {
            return "null".to_owned();
        }

        let request = self.0.stream.as_ref().map_or_else(
            || "null".to_owned(),
            |stream| self.format_stream(stream, false),
        );
        let response = self.0.response_stream().map_or_else(
            || "null".to_owned(),
            |stream| self.format_stream(stream, true),
        );
        let end = if self.0.response_stream().is_some() {
            "null".to_owned()
        } else {
            self.format_payload(MessageSegment::ResponseEnd)
        };
        let failure = self.format_payload(MessageSegment::Failure);
        let timeout = DeclarationBuilder::format_optional(self.0.message.timeout);

        format!(
            "new {DUPLEX}.ExchangeType(timeout: {timeout}, requestStream: {request}, responseStream: {response}, responseEnd: {end}, failure: {failure})"
        )
    }

    pub(crate) fn format_operations(&self) -> String {
        if !self.0.has_response() {
            return "null".to_owned();
        }

        let input = self.format_reader();
        let output = self.format_writer();
        let end = self.format_segment_type(MessageSegment::ResponseEnd);
        let failure = self
            .0
            .failure()
            .map_or_else(String::new, |ty| format!(", {}", ty.to_cs_type()));

        format!(
            "{DUPLEX}.ExchangeOperations.Create<{input}, {output}, {end}{failure}>(type.Exchange!)"
        )
    }

    fn format_segment_type(&self, segment: MessageSegment) -> String {
        Payload::format_type(self.0.find_segment(segment))
    }

    fn format_result(&self) -> String {
        let end = self.format_segment_type(MessageSegment::ResponseEnd);

        match self.0.failure() {
            Some(failure) => format!("{DUPLEX}.CallResult<{end}, {}>", failure.to_cs_type()),
            None => end,
        }
    }

    fn format_reader(&self) -> String {
        format!(
            "{}, {}",
            self.format_segment_type(MessageSegment::MessageItem),
            self.format_segment_type(MessageSegment::MessageEnd)
        )
    }

    fn format_writer(&self) -> String {
        format!(
            "{}, {}",
            self.format_segment_type(MessageSegment::ResponseStart),
            self.format_segment_type(MessageSegment::ResponseItem)
        )
    }

    pub(super) fn write_call(&self, code: &mut CsCode) {
        let name = self.0.message.name.to_pascal_name();
        let result = self.format_result();
        let (handle, operation, suffix, args) =
            match (self.0.stream.is_some(), self.0.response_stream().is_some()) {
                (false, false) => (format!("{TASKS}.Task"), "CallAsync", "Async", result),
                (true, false) => (
                    format!("{DUPLEX}.IUpload"),
                    "Upload",
                    "",
                    format!("{}, {result}", self.format_reader()),
                ),
                (false, true) => (
                    format!("{DUPLEX}.IDownload"),
                    "Download",
                    "",
                    format!("{}, {result}", self.format_writer()),
                ),
                (true, true) => (
                    format!("{DUPLEX}.IDuplexCall"),
                    "StartDuplex",
                    "",
                    format!(
                        "{}, {}, {result}",
                        self.format_reader(),
                        self.format_writer()
                    ),
                ),
            };

        code.write_line(format!("public {handle}<{args}> {name}{suffix}({name} message, {TOKEN} cancellation = default) => base.{operation}<{args}>(message, cancellation);"));
    }

    pub(super) fn write_handler(&self, code: &mut CsCode, handler: &str) {
        let name = self.0.message.name.to_pascal_name();
        let result = self.format_result();
        let mut args = vec![
            format!("{name} message"),
            format!("{DUPLEX}.IRequestContext<{result}> context"),
        ];

        if self.0.stream.is_some() {
            args.push(format!(
                "{DUPLEX}.IStreamReader<{}> reader",
                self.format_reader()
            ));
        }

        if self.0.response_stream().is_some() {
            args.push(format!(
                "{DUPLEX}.IResponseWriter<{}> writer",
                self.format_writer()
            ));
        }

        code.write_line(format!("public virtual {TASKS}.ValueTask<{result}> {handler}({}) => throw new {DUPLEX}.UnhandledRequestException();", args.join(", ")));
    }

    pub(super) fn write_dispatch(&self, code: &mut CsCode, handler: &str) {
        let name = self.0.message.name.to_pascal_name();
        let mut args = vec![
            "body".to_owned(),
            format!("request.GetContext<{}>()", self.format_result()),
        ];

        if self.0.stream.is_some() {
            args.push(format!("request.GetReader<{}>()", self.format_reader()));
        }

        if self.0.response_stream().is_some() {
            args.push(format!("request.GetWriter<{}>()", self.format_writer()));
        }

        code.write_line(format!(
            "case {name} body: return AwaitResultAsync({handler}({}));",
            args.join(", ")
        ));
    }
}
