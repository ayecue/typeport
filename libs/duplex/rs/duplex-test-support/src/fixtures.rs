use std::path::PathBuf;

use calculator_provider::{Add, CalculatorRouter};
use duplex_core::{IncomingStream, NextMessage, PendingConnection, Responder, StreamResponder};
use login_provider::{Credentials, Denial, Login, ServiceRouter, Session, Whoami};

use crate::repository::Repository;

#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/units.generated.rs"]
pub mod units;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/measure_provider.generated.rs"]
pub mod measure_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/releases.generated.rs"]
pub mod releases;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/hooks_provider.generated.rs"]
pub mod hooks_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/hooks_client.generated.rs"]
pub mod hooks_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/calculator_provider.generated.rs"]
pub mod calculator_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/calculator_client.generated.rs"]
pub mod calculator_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/calculator_v2_provider.generated.rs"]
pub mod calculator_v2_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/calculator_provider_migration.generated.rs"]
mod calculator_provider_migration;

pub mod migration {
    use duplex_core::ErrorCode;

    pub use super::calculator_provider_migration::*;
    use super::{calculator_provider as v1, calculator_v2_provider as v2};

    pub struct Upgrade;

    impl CalculationMigration1 for Upgrade {
        fn migrate_add(&self, message: v1::Add) -> Result<v2::Add<'static>, ErrorCode> {
            Ok(v2::Add {
                terms: vec![message.a, message.b].into(),
            })
        }
    }
}

#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/login_provider.generated.rs"]
pub mod login_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/login_client.generated.rs"]
pub mod login_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/vault_provider.generated.rs"]
pub mod vault_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/vault_client.generated.rs"]
pub mod vault_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/legacy_provider.generated.rs"]
pub mod legacy_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/legacy_client.generated.rs"]
pub mod legacy_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/sensor_provider.generated.rs"]
pub mod sensor_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/sensor_client.generated.rs"]
pub mod sensor_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/layouts.generated.rs"]
pub mod layouts;

#[must_use]
pub fn resolve_definition_path(name: &str) -> PathBuf {
    Repository::resolve_duplex().join("fixtures").join(name)
}

pub struct Adder;

impl CalculatorRouter for Adder {
    fn handle_add(&self, request: Add, response: Responder<i64>, _next: NextMessage<Add>) {
        response.respond(request.a + request.b);
    }
}

pub async fn count_to<S>(end: u32, start: S, responder: StreamResponder<S, u64, u32>) {
    let mut items = responder.start(start);

    for number in 1..=end {
        if items.send(number).await.is_err() {
            return;
        }
    }

    items.end((1..=u64::from(end)).sum());
}

pub async fn sum_terms((mut terms, responder): (IncomingStream<(), i64>, Responder<i64>)) {
    let mut sum = 0;

    while let Some(term) = terms.next().await {
        match term {
            Ok(term) => sum += term,
            Err(_) => return,
        }
    }

    responder.respond(sum);
}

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

pub struct Directory;

impl ServiceRouter for Directory {
    fn handle_connect(&self, credentials: Credentials, connection: PendingConnection<Login>) {
        sign_in(credentials, connection);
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

#[cfg(feature = "tokio")]
pub use service::{CalculatorService, serve_calculator};

#[cfg(feature = "tokio")]
mod service {
    use std::collections::BTreeMap;

    use duplex_core::{
        Channel, ChannelOptions, Driver, IncomingStream, NextMessage, NextNotification, Responder,
        StreamResponder, Transport,
    };
    use tokio::task;

    use super::calculator_v2_provider::{
        Add, Calculator, CalculatorRouter, Count, Divide, DivisionFailure, Log, LogRef, Phase,
        Progress, Quotient, Sum,
    };
    use super::migration::{CalculationMigration1 as _, Upgrade};
    use super::{count_to, sum_terms};

    pub struct CalculatorService<D: Driver>(pub Channel<Calculator, D>);

    impl<D: Driver> CalculatorRouter for CalculatorService<D> {
        fn handle_log(&self, message: LogRef<'_>, _next: NextNotification<Log<'static>>) {
            let progress = Progress {
                phase: Phase::Active,
                done_share: None,
                steps: Vec::new().into(),
                counts: BTreeMap::new(),
                note: Some(Some(message.text.into())),
                eta: None,
            };
            let _ = self.0.send(&progress);
        }

        fn handle_add(
            &self,
            message: Add<'static>,
            responder: Responder<i64>,
            _next: NextMessage<Add<'static>>,
        ) {
            responder.respond(message.terms.iter().sum());
        }

        fn handle_divide(
            &self,
            message: Divide,
            responder: Responder<Quotient, DivisionFailure>,
            _next: NextMessage<Divide>,
        ) {
            if message.divisor == 0 {
                responder.fail(DivisionFailure::ByZero);

                return;
            }

            responder.respond(Quotient::WithRemainder {
                value: message.dividend / message.divisor,
                remainder: message.dividend % message.divisor,
            });
        }

        fn handle_count(
            &self,
            message: Count,
            responder: StreamResponder<Phase, u64, u32>,
            _next: NextMessage<Count>,
        ) {
            task::spawn_local(count_to(message.to, Phase::Active, responder));
        }

        fn handle_sum(
            &self,
            _message: Sum,
            stream_pair: (IncomingStream<(), i64>, Responder<i64>),
            _next: NextMessage<Sum>,
        ) {
            task::spawn_local(sum_terms(stream_pair));
        }
    }

    pub fn serve_calculator<D: Driver>(transport: Transport<D>) {
        let channel = Channel::<Calculator, _>::new(&transport, ChannelOptions::default());

        Upgrade.attach(&channel);
        CalculatorService(channel.clone()).attach(&channel);
        task::spawn_local(async move {
            channel.close_event().await;
            drop(transport);
        });
    }
}
