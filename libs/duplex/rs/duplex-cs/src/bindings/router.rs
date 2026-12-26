use duplex_protocol::{MessagePlan, Role, RolePlan, Symbol};
use typedef_cs::{CsCode, CsText};

use super::{DUPLEX, Exchange, Handshake, TASKS};

pub(crate) struct Router<'p, 'd>(pub(crate) RolePlan<'p, 'd>);

impl Router<'_, '_> {
    pub(super) fn handles_open(&self) -> bool {
        self.0.role == Role::Provider && self.0.protocol().handshake.is_declared()
    }

    pub(super) fn is_required(&self) -> bool {
        self.handles_open()
            || self
                .0
                .collect_inbound_messages()
                .any(|message| !message.has_response())
    }

    pub(super) fn has_handlers(&self) -> bool {
        self.handles_open() || self.0.collect_inbound_messages().next().is_some()
    }

    pub(crate) fn write(&self, code: &mut CsCode) {
        if !self.has_handlers() {
            return;
        }

        let name = Symbol::Router(self.0.local_peer()).to_pascal();
        let base = if self.handles_open() {
            "ProviderRouter"
        } else {
            "Router"
        };

        code.write_line("");
        code.write_block(format!("public class {name} : {DUPLEX}.{base}"), |code| {
            if self.handles_open() {
                Handshake::new(self.0.plan).write_handler(code);
            }

            for message in self.0.collect_inbound_messages() {
                let handler = Symbol::Handler(message.message).to_pascal();

                if message.has_response() {
                    Exchange::new(message).write_handler(code, &handler);
                } else {
                    let name = message.message.name.to_pascal_name();

                    code.write_line(format!(
                        "public virtual void {handler}({name} message) {{ }}"
                    ));
                }

                code.write_line("");
            }

            self.write_notifications(code);
            if self
                .0
                .collect_inbound_messages()
                .any(MessagePlan::has_response)
            {
                self.write_requests(code);
            }
        });
    }

    fn write_notifications(&self, code: &mut CsCode) {
        code.write_block(
            format!("public override void Notify({DUPLEX}.Message message)"),
            |code| {
                let mut messages = self
                    .0
                    .collect_inbound_messages()
                    .filter(|message| !message.has_response())
                    .peekable();

                if messages.peek().is_none() {
                    return;
                }

                code.write_block("switch (message)", |code| {
                    for message in messages {
                        let name = message.message.name.to_pascal_name();
                        let handler = Symbol::Handler(message.message).to_pascal();

                        code.write_line(format!(
                            "case {name} notification: {handler}(notification); return;"
                        ));
                    }
                });
            },
        );
    }

    fn write_requests(&self, code: &mut CsCode) {
        code.write_line("");
        code.write_block(format!("public override {TASKS}.ValueTask<object?> DispatchAsync({DUPLEX}.Message message, {DUPLEX}.IInboundRequest request)"), |code| {
            code.write_block("switch (message)", |code| {
                for message in self.0.collect_inbound_messages().filter(|message| message.has_response()) {
                    let handler = Symbol::Handler(message.message).to_pascal();

                    Exchange::new(message).write_dispatch(code, &handler);
                }

                code.write_line("default: return base.DispatchAsync(message, request);");
            });
        });
    }
}
