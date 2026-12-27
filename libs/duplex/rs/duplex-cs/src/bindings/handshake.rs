use duplex_protocol::ProtocolPlan;
use typecast_binary_layout_cs::BinaryStatementBuilder;
use typedef_cs::{CsCode, CsType};

use super::{DUPLEX, Payload, TASKS, TOKEN};

pub(crate) struct Handshake<'p, 'd>(&'p ProtocolPlan<'d>);

impl<'p, 'd> Handshake<'p, 'd> {
    pub(crate) fn new(protocol: &'p ProtocolPlan<'d>) -> Self {
        Self(protocol)
    }

    pub(crate) fn write_payloads(&self, code: &mut CsCode, codec: &BinaryStatementBuilder<'_, '_>) {
        let definition = self.0.protocol;
        let handshake = &definition.handshake;

        for (segment, shape, ty) in [
            ("Open", &self.0.open, &handshake.open),
            ("Ack", &self.0.ack, &handshake.ack),
            ("Refusal", &self.0.refusal, &handshake.refusal),
        ] {
            if let (Some(shape), Some(ty)) = (shape, ty) {
                Payload::write_codec(code, codec, &definition.name, segment, shape, ty);
            }
        }
    }

    pub(crate) fn format_descriptor(&self) -> String {
        let open = if self.0.open.is_some() {
            "OpenPayload"
        } else {
            "null"
        };
        let ack = if self.0.ack.is_some() {
            "AckPayload"
        } else {
            "null"
        };
        let refusal = if self.0.refusal.is_some() {
            "RefusalPayload"
        } else {
            "null"
        };

        format!("new {DUPLEX}.HandshakeType(open: {open}, ack: {ack}, refusal: {refusal})")
    }

    pub(super) fn write_handler(&self, code: &mut CsCode) {
        let open = Payload::format_type(self.0.open.as_ref());
        let ack = Payload::format_type(self.0.ack.as_ref());
        let refusal = Payload::format_type(self.0.refusal.as_ref());
        let argument = if self.0.open.is_some() {
            format!("({open})open!")
        } else {
            "default".to_owned()
        };

        code.write_line(format!("public virtual {TASKS}.ValueTask<{DUPLEX}.HandshakeDecision<{ack}, {refusal}>> HandleHandshake({open} open, {TOKEN} cancellation) => throw new {DUPLEX}.UnhandledRequestException();"));
        code.write_line("");
        code.write_line(format!("public override async {TASKS}.ValueTask<{DUPLEX}.HandshakeValidationOutcome> ValidateAsync(object? open, {TOKEN} cancellation) => await HandleHandshake({argument}, cancellation).ConfigureAwait(false);"));
        code.write_line("");
    }

    pub(super) fn write_properties(&self, code: &mut CsCode) {
        for (name, shape) in [("Ack", &self.0.ack), ("Denial", &self.0.refusal)] {
            if let Some(shape) = shape {
                let ty = shape.to_cs_type();
                let ty = ty.trim_end_matches('?');

                code.write_line("");
                code.write_line(format!("public {ty}? {name} => ({ty}?)base.{name}Payload;"));
            }
        }
    }
}
