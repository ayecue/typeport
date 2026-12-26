use duplex_channel::{NextMessage, Responder};
use duplex_provider::PendingConnection;

use super::login_client;
use super::login_provider::{Credentials, Denial, Login, ServiceRouter, Session, Whoami};

pub struct Directory;

impl Directory {
    #[must_use]
    pub fn create_credentials() -> login_client::Credentials {
        login_client::Credentials {
            user: "ada".to_owned(),
            token: "t0k".to_owned(),
        }
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "a connect handler takes the opening's payload"
    )]
    pub fn sign_in(credentials: Credentials, connection: PendingConnection<Login>) {
        match (credentials.user.as_str(), credentials.token.as_str()) {
            ("ada", "t0k") => connection.accept(Session {
                greeting: format!("hello, {}", credentials.user),
            }),
            ("ada", _) => connection.deny(Denial::WrongToken),
            _ => connection.deny(Denial::UnknownUser),
        }
    }
}

impl ServiceRouter for Directory {
    fn handle_connect(&self, credentials: Credentials, connection: PendingConnection<Login>) {
        Self::sign_in(credentials, connection);
    }

    fn handle_whoami(
        &self,
        _message: Whoami,
        responder: Responder<String>,
        _next: NextMessage<Whoami>,
    ) {
        responder.respond("ada".to_owned());
    }
}
