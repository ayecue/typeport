use std::collections::BTreeMap;

use duplex_channel::{
    ChannelOptions, IncomingStream, NextMessage, NextNotification, Responder, StreamResponder,
    WeakChannel,
};
use duplex_transport::{Driver, Transport};
use tokio::task;

use super::CalculatorStreamFixture;
use super::calculator_v2_provider::{
    Add, Calculator, CalculatorRouter, Count, Divide, DivisionFailure, Log, LogRef, Phase,
    Progress, Quotient, Sum,
};
use super::migration::{CalculationMigration1 as _, Upgrade};

pub struct CalculatorService<D: Driver>(pub WeakChannel<Calculator, D>);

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

        if let Some(channel) = self.0.upgrade() {
            let _ = channel.send(&progress);
        }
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
        task::spawn_local(CalculatorStreamFixture::count_to(
            message.to,
            Phase::Active,
            responder,
        ));
    }

    fn handle_sum(
        &self,
        _message: Sum,
        stream_pair: (IncomingStream<(), i64>, Responder<i64>),
        _next: NextMessage<Sum>,
    ) {
        task::spawn_local(CalculatorStreamFixture::sum_terms(stream_pair));
    }
}

impl<D: Driver> CalculatorService<D> {
    pub fn serve(transport: Transport<D>) {
        let mut provider =
            duplex_provider::Provider::<Calculator, _>::new(&transport, ChannelOptions::default());

        Upgrade.attach(&mut provider);
        Self(provider.weak_channel()).attach(&mut provider);

        let channel = provider.listen().expect("calculator attachment");

        task::spawn_local(async move {
            channel.close_event().await;
            drop(transport);
        });
    }
}
