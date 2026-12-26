use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_client_driver_worker::ClientWorker;
use duplex_core::ErrorCode;
use duplex_provider_driver_worker::ProviderWorker;
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_client::{self, User};
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_transport::{StartError, TransportOptions};
use duplex_transport_worker::{HostError, WorkerBootstrap, WorkerHost};
use wasm_bindgen::JsValue;
use web_sys::MessageChannel;

use crate::support::web::{AsyncTest, Port, WorkerGlobal, WorkerStub};

#[test]
fn should_transfer_ports_in_their_declared_order() {
    let worker = WorkerStub::create("");
    let pairs = [
        MessageChannel::new().unwrap(),
        MessageChannel::new().unwrap(),
    ];
    let retained = Rc::default();
    let host = worker
        .connect(&[(42, pairs[0].port2()), (7, pairs[1].port2())], &retained)
        .unwrap();

    assert_eq!(worker.channels(0), [42, 7]);

    let ports = worker.ports(0);

    assert_eq!(ports.len(), 3);
    for (pair, (port, name)) in pairs.iter().zip(ports[1..].iter().zip(["first", "second"])) {
        pair.port1().post_message(&JsValue::from_str(name)).unwrap();
        assert_eq!(WorkerGlobal::read_message(port), JsValue::from_str(name));
    }

    drop(host);

    // The port closes after the disconnect message, which still reaches the worker.
    let message = WorkerGlobal::read_message(&ports[0]);

    assert_eq!(
        js_sys::Array::from(&message).get(0),
        JsValue::from_str("duplex:disconnected")
    );
    assert_eq!(worker.listeners(), 0);
    assert_eq!(
        retained.take().unwrap().end_reason(),
        Some(ErrorCode::ClosedChannel)
    );
}

#[test]
fn should_leave_ports_with_the_caller_when_the_transfer_fails() {
    let worker = WorkerStub::create("throw");
    let pair = MessageChannel::new().unwrap();
    let retained = Rc::default();
    let result = worker.connect(&[(42, pair.port2())], &retained);

    assert!(matches!(result.err(), Some(HostError::Transfer(_))));
    assert!(retained.take().unwrap().end_reason().is_some());
    assert_eq!(worker.listeners(), 0);
    pair.port1().post_message(&"usable".into()).unwrap();
    assert_eq!(
        WorkerGlobal::read_message(&pair.port2()),
        JsValue::from_str("usable")
    );
}

#[test]
fn should_validate_ports_before_the_setup() {
    let worker = WorkerStub::create("");
    let first = MessageChannel::new().unwrap();
    let second = MessageChannel::new().unwrap();
    let retained = Rc::default();

    assert_eq!(
        worker
            .connect(&[(42, first.port1()), (42, second.port1())], &retained)
            .err(),
        Some(HostError::DuplicateChannel(42))
    );
    assert_eq!(
        worker
            .connect(&[(42, first.port1()), (7, first.port1())], &retained)
            .err(),
        Some(HostError::DuplicatePort(7))
    );
    assert!(retained.take().is_none());
    assert_eq!(worker.received().length(), 0);
}

#[test]
fn should_transfer_nothing_when_the_setup_fails() {
    let worker = WorkerStub::create("");
    let result = WorkerHost::<_, ()>::connect(
        &worker,
        &[],
        ClientWorker,
        TransportOptions::default(),
        |_| Err("setup"),
    );

    assert_eq!(result.err(), Some(HostError::Setup("setup")));
    assert_eq!(worker.received().length(), 0);
    assert_eq!(worker.listeners(), 0);
}

#[test]
fn should_end_the_transport_when_the_worker_fails() {
    let retained = Rc::default();
    let failing = WorkerStub::create("error");

    assert_eq!(
        failing.connect(&[], &retained).err(),
        Some(HostError::Start(StartError(ErrorCode::Panic)))
    );
    assert_eq!(failing.listeners(), 0);

    let worker = WorkerStub::create("");
    let host = worker.connect(&[], &retained).unwrap();

    worker.fail();
    assert_eq!(host.transport().end_reason(), Some(ErrorCode::Panic));
}

#[test]
fn should_serve_channels_over_transferred_ports() {
    WorkerGlobal::install();

    // Installs the panic hook that reports failures.
    drop(Port::create("", &JsValue::UNDEFINED, ""));

    AsyncTest::run("should_serve_channels_over_transferred_ports", async {
        let relayed = MessageChannel::new().unwrap();
        let accept = WorkerBootstrap::accept(|ports| {
            let main = ports
                .claim_main(ProviderWorker, TransportOptions::default())
                .unwrap();
            let dedicated = ports
                .claim_channel(7, ClientWorker, TransportOptions::default())
                .unwrap();
            let mut calculator =
                duplex_provider::Provider::<Calculator, _>::new(&main, ChannelOptions::default());

            Adder.attach(&mut calculator);

            let user = duplex_client::Client::<User, _>::new(&dedicated, ChannelOptions::default())
                .connect()
                .unwrap();

            Ok::<_, &str>((calculator.listen().unwrap(), user))
        });
        let host = WorkerHost::connect(
            &WorkerStub::create("deliver"),
            &[(7, relayed.port2())],
            ClientWorker,
            TransportOptions::default(),
            |transport| {
                duplex_client::Client::<User, _>::new(transport, ChannelOptions::default())
                    .connect()
            },
        )
        .map_err(|_| "the host connects")
        .unwrap();
        let scope = accept.await.unwrap();
        // The other end of the dedicated port starts last.
        let relayed_end = ProviderWorker::prepare_message_port(
            wasm_bindgen::JsCast::unchecked_into(relayed.port1()),
            TransportOptions::default(),
        );
        let mut calculator = duplex_provider::Provider::<Calculator, _>::new(
            relayed_end.transport(),
            ChannelOptions::default(),
        );

        Adder.attach(&mut calculator);

        let _calculator = calculator.listen().unwrap();
        let _relayed_end = relayed_end.start().unwrap();
        let main_sum = host
            .handles()
            .send(&calculator_client::Add { a: 20, b: 22 })
            .unwrap();
        let dedicated_sum = scope
            .handles()
            .1
            .send(&calculator_client::Add { a: 1, b: 2 })
            .unwrap();

        assert_eq!(main_sum.await, Ok(42));
        assert_eq!(dedicated_sum.await, Ok(3));
    });
}
