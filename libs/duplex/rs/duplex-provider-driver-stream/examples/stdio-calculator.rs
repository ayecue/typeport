use duplex_channel::{ChannelOptions, NextMessage, Responder, WeakChannel};
use duplex_provider_driver_stream::{ProviderStream, StreamDriver, StreamOptions};
use duplex_test_support::fixtures::migration::{CalculationMigration1 as _, Upgrade};
use duplex_test_support::fixtures::{CalculatorService, calculator_v2_provider as v2};
use duplex_test_support::local::LocalRuntime;
use tokio::task;
use v2::{Calculator, CalculatorRouter, Confirm, Divide, DivisionFailure, Quotient};

struct ConfirmedDivision(WeakChannel<Calculator, StreamDriver<ProviderStream>>);

impl CalculatorRouter for ConfirmedDivision {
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
}

fn main() {
    LocalRuntime::run(async {
        let owner = ProviderStream::prepare_reserved_stdio(StreamOptions::default())
            .expect("reserve stdout for calculator messages");
        let mut provider = duplex_provider::Provider::<Calculator, _>::new(
            owner.transport(),
            ChannelOptions::default(),
        );

        Upgrade.attach(&mut provider);
        ConfirmedDivision(provider.weak_channel()).attach(&mut provider);
        CalculatorService(provider.weak_channel()).attach(&mut provider);

        let channel = provider.listen().expect("calculator attachment");
        let _transport = owner.start().expect("start standard I/O");

        channel.close_event().await;
    });
}
