use duplex_channel::{ChannelOptions, NextMessage, NextNotification, Responder, WeakChannel};
use duplex_client::{Client, ClientChannel};
use duplex_provider::{Provider, ProviderChannel};
use duplex_transport::{Driver, Transport};
use tokio::task;

use crate::fixtures::calculator_client::{Confirm as ClientConfirm, User, UserRouter};
use crate::fixtures::calculator_provider::{
    Add, Calculator, CalculatorRouter, Confirm, Count, Divide, DivisionFailure, Log, LogRef, Phase,
    Quotient, Sum,
};
use crate::fixtures::login_provider::{Service, ServiceRouter};
use crate::fixtures::migration::{CalculationMigration1, Upgrade};
use crate::fixtures::tracking_provider::{
    Echo, Event, EventRef, Position, PositionRef, Tracker, TrackerRouter,
};
use crate::fixtures::vault_provider::{Keeper, KeeperRouter, Reveal};
use crate::fixtures::{CalculatorStreamFixture, Directory, calculator_v2_provider as calc_v2};

pub struct ConfirmedDivision<D: Driver>(pub WeakChannel<Calculator, D>);

impl<D: Driver> CalculatorRouter for ConfirmedDivision<D> {
    fn handle_log(&self, _message: LogRef<'_>, _next: NextNotification<Log<'static>>) {}

    fn handle_add(&self, message: Add, responder: Responder<i64>, _next: NextMessage<Add>) {
        responder.respond(message.a + message.b);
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

        let Some(channel) = self.0.upgrade() else {
            return;
        };
        let Ok(confirmation) = channel.send(&Confirm {
            question: format!("divide {} by {}?", message.dividend, message.divisor).into(),
        }) else {
            return;
        };

        task::spawn_local(async move {
            match confirmation.await {
                Ok(true) => responder.respond(Quotient::WithRemainder {
                    value: message.dividend / message.divisor,
                    remainder: message.dividend % message.divisor,
                }),
                Ok(false) => responder.fail(DivisionFailure::Refusal),
                Err(_) => drop(responder),
            }
        });
    }

    fn handle_count(
        &self,
        message: Count,
        stream: duplex_channel::StreamResponder<Phase, u64, u32>,
        _next: NextMessage<Count>,
    ) {
        task::spawn_local(CalculatorStreamFixture::count_to(
            message.to,
            Phase::Active,
            stream,
        ));
    }

    fn handle_sum(
        &self,
        _message: Sum,
        stream: (duplex_channel::IncomingStream<(), i64>, Responder<i64>),
        _next: NextMessage<Sum>,
    ) {
        task::spawn_local(CalculatorStreamFixture::sum_terms(stream));
    }
}

pub struct VaultKeeper;

impl KeeperRouter for VaultKeeper {
    fn handle_reveal(
        &self,
        message: Reveal<'static>,
        responder: Responder<String>,
        _next: NextMessage<Reveal<'static>>,
    ) {
        responder.respond(format!("the {}", message.name));
    }
}

pub struct EchoTracker;

impl TrackerRouter for EchoTracker {
    fn handle_event(&self, _message: EventRef<'_>, _next: NextNotification<Event<'static>>) {}

    fn handle_position(
        &self,
        _message: PositionRef<'_>,
        _next: NextNotification<Position<'static>>,
    ) {
    }

    fn handle_echo(&self, message: Echo, responder: Responder<u32>, _next: NextMessage<Echo>) {
        responder.respond(message.value);
    }
}

pub struct ProviderBundle<D: Driver> {
    pub calculator: ProviderChannel<Calculator, D>,
    pub login: ProviderChannel<Service, D>,
    pub tracking: ProviderChannel<Tracker, D>,
    pub vault: Option<ProviderChannel<Keeper, D>>,
}

pub fn attach_calculator_provider<D: Driver>(
    transport: &Transport<D>,
    options: ChannelOptions,
) -> ProviderChannel<Calculator, D> {
    let mut provider = Provider::<Calculator, _>::new(transport, options);

    ConfirmedDivision(provider.weak_channel()).attach(&mut provider);

    provider.listen().expect("calculator provider listens")
}

pub fn attach_all_providers<D: Driver>(
    transport: &Transport<D>,
    options: ChannelOptions,
    secure: bool,
) -> ProviderBundle<D> {
    let calculator = attach_calculator_provider(transport, options.clone());

    let mut login_provider = Provider::<Service, _>::new(transport, options.clone());

    Directory.attach(&mut login_provider);

    let login = login_provider.listen().expect("login provider listens");

    let mut tracking_provider = Provider::<Tracker, _>::new(transport, options.clone());

    EchoTracker.attach(&mut tracking_provider);

    let tracking = tracking_provider
        .listen()
        .expect("tracking provider listens");

    let vault = if secure {
        let mut vault_provider = Provider::<Keeper, _>::new(transport, options);

        VaultKeeper.attach(&mut vault_provider);

        Some(vault_provider.listen().expect("vault provider listens"))
    } else {
        None
    };

    ProviderBundle {
        calculator,
        login,
        tracking,
        vault,
    }
}

pub struct ConfirmationPolicy {
    pub approved_prefix: String,
    pub observed: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
}

impl ConfirmationPolicy {
    #[must_use]
    pub fn approve_all() -> Self {
        Self {
            approved_prefix: String::new(),
            observed: std::rc::Rc::default(),
        }
    }

    #[must_use]
    pub fn approve_prefix(prefix: impl Into<String>) -> Self {
        Self {
            approved_prefix: prefix.into(),
            observed: std::rc::Rc::default(),
        }
    }
}

impl UserRouter for ConfirmationPolicy {
    fn handle_confirm(
        &self,
        message: ClientConfirm<'static>,
        responder: Responder<bool>,
        _next: NextMessage<ClientConfirm<'static>>,
    ) {
        let question = message.question.into_owned();
        let approved =
            self.approved_prefix.is_empty() || question.starts_with(&self.approved_prefix);

        self.observed.borrow_mut().push(question);
        responder.respond(approved);
    }
}

pub struct ConfirmedDivisionV2<D: Driver>(pub WeakChannel<calc_v2::Calculator, D>);

impl<D: Driver> calc_v2::CalculatorRouter for ConfirmedDivisionV2<D> {
    fn handle_log(
        &self,
        _message: calc_v2::LogRef<'_>,
        _next: NextNotification<calc_v2::Log<'static>>,
    ) {
    }

    fn handle_add(
        &self,
        message: calc_v2::Add<'static>,
        responder: Responder<i64>,
        _next: NextMessage<calc_v2::Add<'static>>,
    ) {
        responder.respond(message.terms.iter().copied().sum());
    }

    fn handle_divide(
        &self,
        message: calc_v2::Divide,
        responder: Responder<calc_v2::Quotient, calc_v2::DivisionFailure>,
        _next: NextMessage<calc_v2::Divide>,
    ) {
        if message.divisor == 0 {
            responder.fail(calc_v2::DivisionFailure::ByZero);

            return;
        }

        let Some(channel) = self.0.upgrade() else {
            return;
        };
        let Ok(confirmation) = channel.send(&calc_v2::Confirm {
            question: format!("divide {} by {}?", message.dividend, message.divisor).into(),
        }) else {
            return;
        };

        task::spawn_local(async move {
            match confirmation.await {
                Ok(true) => responder.respond(calc_v2::Quotient::WithRemainder {
                    value: message.dividend / message.divisor,
                    remainder: message.dividend % message.divisor,
                }),
                Ok(false) => responder.fail(calc_v2::DivisionFailure::Refusal),
                Err(_) => drop(responder),
            }
        });
    }

    fn handle_count(
        &self,
        message: calc_v2::Count,
        stream: duplex_channel::StreamResponder<calc_v2::Phase, u64, u32>,
        _next: NextMessage<calc_v2::Count>,
    ) {
        task::spawn_local(CalculatorStreamFixture::count_to(
            message.to,
            calc_v2::Phase::Active,
            stream,
        ));
    }

    fn handle_sum(
        &self,
        _message: calc_v2::Sum,
        stream: (duplex_channel::IncomingStream<(), i64>, Responder<i64>),
        _next: NextMessage<calc_v2::Sum>,
    ) {
        task::spawn_local(CalculatorStreamFixture::sum_terms(stream));
    }
}

pub fn attach_calculator_v2_provider<D: Driver>(
    transport: &Transport<D>,
    options: ChannelOptions,
    with_migration: bool,
) -> ProviderChannel<calc_v2::Calculator, D> {
    let mut provider = Provider::<calc_v2::Calculator, _>::new(transport, options);

    if with_migration {
        Upgrade.attach(&mut provider);
    }

    calc_v2::CalculatorRouter::attach(ConfirmedDivisionV2(provider.weak_channel()), &mut provider);

    provider.listen().expect("calculator v2 provider listens")
}

pub fn attach_calculator_client<D: Driver>(
    transport: &Transport<D>,
    options: ChannelOptions,
    policy: ConfirmationPolicy,
) -> ClientChannel<User, D> {
    let mut client = Client::<User, _>::new(transport, options);

    policy.attach(&mut client);

    client.connect().expect("calculator client connects")
}
