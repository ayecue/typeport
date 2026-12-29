use duplex_protocol::{Role, RolePlan, Symbol};
use typedef_cs::{CsCode, CsText, CsType};

use super::{DUPLEX, Exchange, Handshake, Router};
use crate::declarations::DeclarationBuilder;

pub(crate) struct Channel<'p, 'd>(pub(crate) RolePlan<'p, 'd>);

impl Channel<'_, '_> {
    pub(crate) fn write(&self, code: &mut CsCode) {
        let role = DeclarationBuilder::to_role_name(self.0.role);
        let name = Symbol::Channel(self.0.local_peer()).to_pascal();
        let router = Router(self.0);

        code.write_line("");
        code.write_block(
            format!("public sealed class {name} : {DUPLEX}.{role}Channel"),
            |code| {
                if router.has_handlers() {
                    self.write_constructor(code, &name, true);
                }

                if !router.is_required() {
                    self.write_constructor(code, &name, false);
                }

                if self.0.role == Role::Client {
                    Handshake::new(self.0.plan).write_properties(code);
                }

                for message in self
                    .0
                    .plan
                    .collect_inbound_messages(self.0.role.remote_role())
                {
                    code.write_line("");

                    if message.has_response() {
                        Exchange::new(message).write_call(code);
                    } else {
                        let name = message.message.name.to_pascal_name();

                        code.write_line(format!(
                            "public void Send({name} message) => base.Send(message);"
                        ));
                    }
                }
            },
        );
    }

    fn write_constructor(&self, code: &mut CsCode, name: &str, with_router: bool) {
        let protocol = self.0.protocol().name.to_pascal_name();
        let role = DeclarationBuilder::to_role_name(self.0.role);
        let mut args = vec![format!("{DUPLEX}.Transport transport")];
        let open = match (self.0.role, self.0.plan.open.as_ref()) {
            (Role::Client, Some(ty)) => {
                args.push(format!("{} open", ty.to_cs_type()));

                ", open"
            }
            (Role::Client, None) => ", null",
            (Role::Provider, _) if Router(self.0).handles_open() => ", router",
            (Role::Provider, _) => "",
        };
        let router = if with_router {
            args.push(format!(
                "{} router",
                Symbol::Router(self.0.local_peer()).to_pascal()
            ));

            "router".to_owned()
        } else {
            format!("{DUPLEX}.Router.None")
        };

        args.push(format!("{DUPLEX}.{role}Options? options = null"));
        code.write_line("");
        code.write_line(format!("public {name}({}) : base(transport, {protocol}.Binding, {router}, options{open}) {{ }}", args.join(", ")));
    }
}
