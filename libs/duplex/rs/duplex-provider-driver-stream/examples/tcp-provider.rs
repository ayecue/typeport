//! One loopback connection for the .NET stream driver tests.
#[cfg(test)]
#[path = "tcp-provider/tests.rs"]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_provider::{Provider, ProviderChannel};
use duplex_provider_driver_stream::{ProviderStream, StreamDriver, StreamOptions};
use duplex_test_support::fixtures::calculator_provider::{
    Add, Calculator, Confirm, Count, Divide, DivisionFailure, Phase, Quotient, Sum,
};
use duplex_test_support::fixtures::login_provider::{Service, ServiceRouter};
use duplex_test_support::fixtures::{CalculatorStreamFixture, Directory};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{PreparedTransport, Security, SecurityRole, Transport};
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tokio::task;

struct CalculatorService;

impl CalculatorService {
    fn listen(
        transport: &Transport<StreamDriver<ProviderStream>>,
    ) -> ProviderChannel<Calculator, StreamDriver<ProviderStream>> {
        let options = ChannelOptions {
            stream_window: Some(8),
            ..ChannelOptions::default()
        };
        let calculator = Provider::<Calculator, _>::new(transport, options);
        let weak = calculator.weak_channel();

        // The first request in each direction must remain live at the same time.
        calculator.handle(move |add: Add, response, _| {
            let Some(channel) = weak.upgrade() else {
                return;
            };
            let Ok(confirmation) = channel.send(&Confirm {
                question: format!("add {} and {}?", add.a, add.b).into(),
            }) else {
                return;
            };

            task::spawn_local(async move {
                if matches!(confirmation.await, Ok(true)) {
                    response.respond(add.a + add.b);
                }
            });
        });
        calculator.handle(|divide: Divide, response, _| {
            if divide.divisor == 0 {
                response.fail(DivisionFailure::ByZero);
            } else {
                response.respond(Quotient::WithRemainder {
                    value: divide.dividend / divide.divisor,
                    remainder: divide.dividend % divide.divisor,
                });
            }
        });
        calculator.handle(|count: Count, response, _| {
            task::spawn_local(CalculatorStreamFixture::count_to(
                count.to,
                Phase::Active,
                response,
            ));
        });
        calculator.handle(|_: Sum, stream, _| {
            task::spawn_local(CalculatorStreamFixture::sum_terms(stream));
        });

        calculator.listen().unwrap()
    }
}

struct Server;

impl Server {
    async fn serve(owner: PreparedTransport<StreamDriver<ProviderStream>>) {
        let mut service = Provider::<Service, _>::new(owner.transport(), ChannelOptions::default());
        let stalled_connection = RefCell::new(None);

        Directory.attach(&mut service);
        service.handle_connect(move |credentials, connection| {
            if credentials.user == "stall" {
                stalled_connection.replace(Some(connection));
                println!("pending");
            } else {
                Directory::sign_in(credentials, connection);
            }
        });

        let login = Rc::new(Notify::new());
        let login_signal = Rc::clone(&login);

        service.subscribe_ack(move |_| login_signal.notify_one());

        let _service = service.listen().unwrap();
        let transport = owner.start().unwrap();

        // A calculator Open sent before login needs a retry on Listen.
        tokio::select! {
            () = login.notified() => {}
            () = transport.driver().await_disconnect() => return,
        }

        let _calculator = CalculatorService::listen(&transport);

        transport.driver().await_disconnect().await;
    }
}

fn main() {
    let secure = std::env::args().nth(1).as_deref() == Some("secure");

    LocalRuntime::run(async move {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();

        println!("{}", listener.local_addr().unwrap().port());

        let (socket, _) = listener.accept().await.unwrap();
        let mut options = StreamOptions::default();

        if secure {
            let security = Security::new(SecurityRole::Responder)
                .with_identity([2; 32])
                .with_pinned_keys(vec![Security::derive_public_key([1; 32])])
                .with_batch_signatures();

            options = options.with_security(security);
        }

        Server::serve(ProviderStream::prepare_tcp(socket, options).unwrap()).await;
    });
}
