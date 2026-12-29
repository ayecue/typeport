use std::env;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_client::{Client, ClientChannel, ClientState};
use duplex_core::ErrorCode;
use duplex_provider_driver_websocket::OriginPolicy;
use duplex_test_support::drivers::ConfirmationPolicy;
use duplex_test_support::drivers::http::{HttpMode, HttpTestClient, HttpTestProvider};
use duplex_test_support::drivers::stdio::{ProcessTestClient, StdioTestProvider};
use duplex_test_support::drivers::tcp::{TcpTestClient, TcpTestProvider, TcpTestRelay};
use duplex_test_support::drivers::tls::TestTls;
use duplex_test_support::drivers::websocket::{WebSocketTestClient, WebSocketTestProvider};
use duplex_test_support::fixtures::calculator_client::{
    Add, Count, Divide, DivisionFailure, Log, Phase, Quotient, Sum, User, UserRouter,
};
use duplex_test_support::fixtures::login_client::{Credentials, Denial, Member, Whoami};
use duplex_test_support::fixtures::tracking_client::{Echo, Event, Observer, Position};
use duplex_test_support::fixtures::vault_client::{Asker, Reveal};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{Driver, Error, Transport};
use serde::Deserialize;
use tokio::sync::oneshot;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct E2eVector {
    add: AddCase,
    post_cancel_add: AddCase,
    approved_prefix: String,
    divide: DivideCases,
    large_notification_bytes: usize,
    count: CountCase,
    cancel_count: CancelCountCase,
    sum: SumCase,
    login: LoginCase,
    vault: VaultCase,
    tracking: TrackingCase,
}

#[derive(Deserialize)]
struct AddCase {
    a: i64,
    b: i64,
    expected: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DivideCases {
    success: DivideSuccess,
    by_zero: DivideInput,
    refused: DivideInput,
    expected_questions: Vec<String>,
}

#[derive(Deserialize)]
struct DivideSuccess {
    dividend: i64,
    divisor: i64,
    precision: u8,
    value: i64,
    remainder: i64,
}

#[derive(Deserialize)]
struct DivideInput {
    dividend: i64,
    divisor: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CountCase {
    to: u32,
    expected_end: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CancelCountCase {
    to: u32,
    read_before_cancel: usize,
}

#[derive(Deserialize)]
struct SumCase {
    count: i64,
    expected: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoginCase {
    valid_user: String,
    valid_token: String,
    expected_greeting: String,
    wrong_token: String,
    unknown_user: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VaultCase {
    secret_name: String,
    expected_secret: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrackingCase {
    echo_value: u32,
    positions: Vec<PositionCase>,
    event_text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PositionCase {
    entity_id: u32,
    text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Suite {
    Full,
    LoginWrongToken,
    LoginUnknownUser,
    UntrustedKey,
    V2Migration,
    VersionRefusal,
}

impl Suite {
    fn parse(value: &str) -> Self {
        match value {
            "full" => Self::Full,
            "login-wrong-token" => Self::LoginWrongToken,
            "login-unknown-user" => Self::LoginUnknownUser,
            "untrusted-key" => Self::UntrustedKey,
            "v2-migration" => Self::V2Migration,
            "version-refusal" => Self::VersionRefusal,
            other => panic!("unknown suite: {other}"),
        }
    }
}

fn load_vector() -> E2eVector {
    let path = Path::new(env!("TYPEPORT_TESTS")).join("duplex/vectors/e2e.json");
    let text = std::fs::read_to_string(&path).expect("read e2e.json");

    serde_json::from_str(&text).expect("parse e2e.json")
}

fn channel_options() -> ChannelOptions {
    ChannelOptions {
        stream_window: Some(8),
        ..ChannelOptions::default()
    }
}

async fn run_calculator_workload<D: Driver>(
    calc: &ClientChannel<User, D>,
    observed: &Rc<std::cell::RefCell<Vec<String>>>,
    vector: &E2eVector,
) {
    // 1. Unary Add
    let sum = calc
        .send(&Add {
            a: vector.add.a,
            b: vector.add.b,
        })
        .expect("send Add")
        .await
        .expect("Add succeeds");

    assert_eq!(sum, vector.add.expected, "Add mismatch");

    // 2. Concurrent Divide + reverse Confirm + ByZero + Refusal
    let success_call = calc
        .send(&Divide {
            dividend: vector.divide.success.dividend,
            divisor: vector.divide.success.divisor,
            precision: Some(vector.divide.success.precision),
        })
        .expect("send Divide success");
    let zero_call = calc
        .send(&Divide {
            dividend: vector.divide.by_zero.dividend,
            divisor: vector.divide.by_zero.divisor,
            precision: None,
        })
        .expect("send Divide by_zero");
    let refused_call = calc
        .send(&Divide {
            dividend: vector.divide.refused.dividend,
            divisor: vector.divide.refused.divisor,
            precision: None,
        })
        .expect("send Divide refused");

    let (success, zero, refused) = tokio::join!(success_call, zero_call, refused_call);

    assert_eq!(
        success,
        Ok(Quotient::WithRemainder {
            value: vector.divide.success.value,
            remainder: vector.divide.success.remainder,
        })
    );
    assert_eq!(zero, Err(Error::Failure(DivisionFailure::ByZero)));
    assert_eq!(refused, Err(Error::Failure(DivisionFailure::Refusal)));

    let mut questions = observed.borrow().clone();

    questions.sort();
    assert_eq!(questions, vector.divide.expected_questions);

    // 3. Large fragmented notification
    let large_text = "x".repeat(vector.large_notification_bytes);

    calc.send(&Log {
        text: large_text.as_str().into(),
    })
    .expect("send large Log");

    // 4. Download stream exceeding streamWindow (64 > 8)
    let mut download = calc
        .send(&Count {
            to: vector.count.to,
        })
        .expect("send Count");

    assert_eq!(download.start().await, Ok(Phase::Active));

    let mut items = Vec::new();

    while let Some(item) = download.next().await {
        items.push(item.expect("stream item"));
    }

    assert_eq!(items, (1..=vector.count.to).collect::<Vec<_>>());
    assert_eq!(download.end().await, Ok(vector.count.expected_end));

    // 5. Upload stream exceeding streamWindow (40 > 8)
    let (mut upload, sum_response) = calc.send(&Sum {}).expect("send Sum");

    for term in 1..=vector.sum.count {
        upload.send(&term).await.expect("send term");
    }

    upload.end(&()).await.expect("end upload");
    assert_eq!(sum_response.await, Ok(vector.sum.expected));

    // 6. Stream cancellation + recovery
    let mut cancel_dl = calc
        .send(&Count {
            to: vector.cancel_count.to,
        })
        .expect("send cancel Count");

    assert_eq!(cancel_dl.start().await, Ok(Phase::Active));
    for expected in 1..=u32::try_from(vector.cancel_count.read_before_cancel).unwrap() {
        let item = cancel_dl.next().await.expect("item").expect("ok");

        assert_eq!(item, expected);
    }

    drop(cancel_dl);

    let post_cancel = calc
        .send(&Add {
            a: vector.post_cancel_add.a,
            b: vector.post_cancel_add.b,
        })
        .expect("send post-cancel Add")
        .await
        .expect("post-cancel Add succeeds");

    assert_eq!(post_cancel, vector.post_cancel_add.expected);
}

async fn run_suite_on_transport<D: Driver, F, R>(
    transport: &Transport<D>,
    start: F,
    suite: Suite,
    secure: bool,
    vector: &E2eVector,
) -> R
where
    F: FnOnce() -> R,
{
    match suite {
        Suite::Full => {
            let policy = ConfirmationPolicy::approve_prefix(&vector.approved_prefix);
            let observed = Rc::clone(&policy.observed);

            let mut calc_client = Client::<User, _>::new(transport, channel_options());

            policy.attach(&mut calc_client);

            let calc = calc_client.connect().expect("calculator client connects");

            let login_client = Client::<Member, _>::new(transport, channel_options());
            let login = login_client
                .open(&Credentials {
                    user: vector.login.valid_user.as_str().into(),
                    token: vector.login.valid_token.as_str().into(),
                })
                .expect("login client opens");

            let tracking = Client::<Observer, _>::new(transport, channel_options())
                .connect()
                .expect("tracking client connects");

            let vault = Client::<Asker, _>::new(transport, channel_options())
                .connect()
                .expect("vault client connects");

            let started = start();

            run_calculator_workload(&calc, &observed, vector).await;

            // 7. Multiplexed Login handshake ack + Whoami
            let whoami = login
                .send(&Whoami {})
                .expect("send Whoami")
                .await
                .expect("Whoami succeeds");

            assert_eq!(whoami, vector.login.valid_user);
            match login.state() {
                ClientState::Active(active) => {
                    assert_eq!(
                        active.ack().map(|session| session.greeting.as_ref()),
                        Some(vector.login.expected_greeting.as_str())
                    );
                }
                _ => panic!("expected active login state"),
            }

            // 8. Multiplexed Tracking snapshots + Event + Echo
            for pos in &vector.tracking.positions {
                tracking
                    .send(&Position {
                        entity_id: pos.entity_id,
                        text: pos.text.as_str().into(),
                    })
                    .expect("send Position");
            }

            tracking
                .send(&Event {
                    text: vector.tracking.event_text.as_str().into(),
                })
                .expect("send Event");

            let echoed = tracking
                .send(&Echo {
                    value: vector.tracking.echo_value,
                })
                .expect("send Echo")
                .await
                .expect("Echo succeeds");

            assert_eq!(echoed, vector.tracking.echo_value);

            // 9. Multiplexed Vault security enforcement
            let secret = match vault.send(&Reveal {
                name: vector.vault.secret_name.as_str().into(),
            }) {
                Ok(fut) => fut.await,
                Err(err) => Err(err),
            };

            if secure {
                assert_eq!(secret, Ok(vector.vault.expected_secret.clone()));
            } else {
                assert_eq!(
                    secret,
                    Err(Error::ChannelEnd(ErrorCode::Insecure)),
                    "Vault must reject cleartext transport as Insecure"
                );
            }

            calc.close(ErrorCode::ClosedChannel);
            login.close(ErrorCode::ClosedChannel);
            tracking.close(ErrorCode::ClosedChannel);
            vault.close(ErrorCode::ClosedChannel);

            started
        }
        Suite::V2Migration => {
            let policy = ConfirmationPolicy::approve_prefix(&vector.approved_prefix);
            let observed = Rc::clone(&policy.observed);

            let mut calc_client = Client::<User, _>::new(transport, channel_options());

            policy.attach(&mut calc_client);

            let calc = calc_client.connect().expect("calculator client connects");

            let started = start();

            run_calculator_workload(&calc, &observed, vector).await;
            calc.close(ErrorCode::ClosedChannel);

            started
        }
        Suite::VersionRefusal => {
            let (tx, rx) = oneshot::channel();
            let tx = std::cell::RefCell::new(Some(tx));
            let mut calc_client = Client::<User, _>::new(transport, channel_options());

            ConfirmationPolicy::approve_all().attach(&mut calc_client);
            calc_client.subscribe_failure(move |failure| {
                if let Some(sender) = tx.borrow_mut().take() {
                    let _ = sender.send((failure.reason(), failure.version_refusal().is_some()));
                }
            });

            let _calc = calc_client.connect().expect("calculator client connects");

            let started = start();
            let (reason, has_version_refusal) = tokio::time::timeout(Duration::from_secs(10), rx)
                .await
                .expect("version refusal timed out")
                .expect("version refusal channel");

            assert_eq!(reason, ErrorCode::VersionMismatch);
            assert!(has_version_refusal, "expected version refusal detail");

            started
        }
        Suite::LoginWrongToken | Suite::LoginUnknownUser => {
            let (user, token, expected) = if suite == Suite::LoginWrongToken {
                (
                    vector.login.valid_user.as_str(),
                    vector.login.wrong_token.as_str(),
                    Denial::WrongToken,
                )
            } else {
                (
                    vector.login.unknown_user.as_str(),
                    vector.login.valid_token.as_str(),
                    Denial::UnknownUser,
                )
            };

            let (tx, rx) = oneshot::channel();
            let tx = std::cell::RefCell::new(Some(tx));
            let login_client = Client::<Member, _>::new(transport, channel_options());

            login_client.subscribe_failure(move |failure| {
                if let Some(sender) = tx.borrow_mut().take() {
                    let _ = sender.send((failure.reason(), failure.refusal().copied()));
                }
            });

            let _login = login_client
                .open(&Credentials {
                    user: user.into(),
                    token: token.into(),
                })
                .expect("login client opens");

            let started = start();

            let (reason, refusal) = tokio::time::timeout(Duration::from_secs(10), rx)
                .await
                .expect("login denial timed out")
                .expect("login denial channel");

            assert_eq!(reason, ErrorCode::Denial);
            assert_eq!(refusal, Some(expected));

            started
        }
        Suite::UntrustedKey => {
            let mut calc_client = Client::<User, _>::new(transport, channel_options());

            ConfirmationPolicy::approve_all().attach(&mut calc_client);

            let calc = calc_client.connect().expect("calculator client connects");

            let started = start();

            let result = tokio::time::timeout(
                Duration::from_secs(10),
                calc.send(&Add { a: 1, b: 2 }).expect("send Add"),
            )
            .await
            .expect("untrusted handshake timed out");

            match result {
                Err(Error::ChannelEnd(ErrorCode::Insecure | ErrorCode::ConnectionLoss)) => {}
                other => {
                    panic!("expected Insecure or ConnectionLoss for untrusted key, got {other:?}")
                }
            }

            started
        }
    }
}

fn parse_http_mode(value: &str) -> HttpMode {
    match value {
        "long-poll" => HttpMode::LongPoll,
        "events" => HttpMode::Events,
        "stream" => HttpMode::Stream,
        other => panic!("unknown HTTP mode: {other}"),
    }
}

fn announce(message: &str) {
    println!("READY {message}");
    std::io::stdout().flush().expect("flush stdout");
}

struct ParsedArgs {
    secure: bool,
    untrusted: bool,
    tls_dir: Option<PathBuf>,
    suite: Suite,
    positional: Vec<String>,
}

fn parse_args(raw: &[String]) -> ParsedArgs {
    let mut secure = false;
    let mut untrusted = false;
    let mut tls_dir = None;
    let mut suite = Suite::Full;
    let mut positional = Vec::new();
    let mut i = 0;

    while i < raw.len() {
        let in_stdio_child =
            positional.len() >= 2 && positional[0] == "client" && positional[1] == "stdio";

        if !in_stdio_child {
            match raw[i].as_str() {
                "--secure" => {
                    secure = true;
                    i += 1;
                    continue;
                }
                "--untrusted" => {
                    untrusted = true;
                    i += 1;
                    continue;
                }
                "--tls" => {
                    let next = raw.get(i + 1).expect("--tls requires a directory");

                    tls_dir = Some(PathBuf::from(next));
                    i += 2;
                    continue;
                }
                "--suite" => {
                    let next = raw.get(i + 1).expect("--suite requires a value");

                    suite = Suite::parse(next);
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }

        positional.push(raw[i].clone());
        i += 1;
    }

    ParsedArgs {
        secure,
        untrusted,
        tls_dir,
        suite,
        positional,
    }
}

fn main() {
    let raw: Vec<String> = env::args().skip(1).collect();
    let parsed = parse_args(&raw);
    let secure = parsed.secure;
    let untrusted = parsed.untrusted;
    let tls_dir = parsed.tls_dir;
    let suite = parsed.suite;
    let args: Vec<&str> = parsed.positional.iter().map(String::as_str).collect();

    match args.as_slice() {
        ["cert", dir] => {
            TestTls::write_self_signed(Path::new(dir)).expect("generate TLS certificate");
        }
        ["provider", "stdio"] => {
            LocalRuntime::run(async move {
                StdioTestProvider::serve(secure, true)
                    .await
                    .expect("stdio provider");
            });
        }
        ["provider", "tcp"] => {
            LocalRuntime::run_until_eof(async move {
                let provider = if let Some(dir) = &tls_dir {
                    TcpTestProvider::bind_tls(dir).await.expect("bind TCP TLS")
                } else {
                    TcpTestProvider::bind(secure, true).await.expect("bind TCP")
                };

                announce(&provider.local_addr().port().to_string());

                loop {
                    let _ = provider.serve_one().await;
                }
            });
        }
        ["provider", "tcp-v2" | "tcp-v2-strict"] => {
            let with_migration = args[1] == "tcp-v2";

            LocalRuntime::run_until_eof(async move {
                let provider = TcpTestProvider::bind_v2(with_migration)
                    .await
                    .expect("bind TCP v2");

                announce(&provider.local_addr().port().to_string());

                loop {
                    let _ = provider.serve_one().await;
                }
            });
        }
        ["relay", "tcp", upstream_port] => {
            let upstream_port: u16 = upstream_port.parse().expect("upstream port");

            LocalRuntime::run_until_eof(async move {
                let relay = TcpTestRelay::bind(upstream_port, secure, true)
                    .await
                    .expect("bind TCP relay");

                announce(&relay.local_addr().port().to_string());

                loop {
                    let _ = relay.serve_one().await;
                }
            });
        }
        ["provider", "http", mode] => {
            let mode = parse_http_mode(mode);

            LocalRuntime::run_until_eof(async move {
                HttpTestProvider::serve_mode(mode, secure, true, Some("*".to_owned()), |addr| {
                    announce(&format!("http://{addr}/duplex"));
                })
                .await
                .expect("serve HTTP");
            });
        }
        ["provider", "ws"] => {
            LocalRuntime::run_until_eof(async move {
                let mut provider = WebSocketTestProvider::bind(secure, true, OriginPolicy::Any)
                    .await
                    .expect("bind WS");

                announce(&format!("ws://{}/duplex", provider.local_addr()));
                provider.serve().await;
            });
        }
        ["client", "stdio", program, rest @ ..] => {
            let vector = load_vector();
            let program = (*program).to_owned();
            let rest: Vec<String> = rest.iter().map(|s| (*s).to_owned()).collect();

            LocalRuntime::run(async move {
                let prepared =
                    ProcessTestClient::prepare(&program, &rest).expect("prepare stdio process");
                let transport = prepared.transport().clone();
                let process = run_suite_on_transport(
                    &transport,
                    || prepared.start().expect("start stdio process"),
                    suite,
                    false,
                    &vector,
                )
                .await;
                let exit = process
                    .stop(Duration::from_secs(5))
                    .await
                    .expect("stop child");

                assert!(
                    exit.status.is_some_and(|status| status.success()),
                    "child exited cleanly: {exit:?}"
                );
            });
        }
        ["client", "tcp", port] => {
            let port: u16 = port.parse().expect("port");
            let vector = load_vector();

            LocalRuntime::run(async move {
                let prepared = if let Some(dir) = &tls_dir {
                    TcpTestClient::prepare_tls(port, dir)
                        .await
                        .expect("prepare TCP TLS")
                } else {
                    TcpTestClient::prepare(port, secure, true, untrusted)
                        .await
                        .expect("prepare TCP")
                };
                let transport = prepared.transport().clone();
                let _started = run_suite_on_transport(
                    &transport,
                    || prepared.start().expect("start TCP"),
                    suite,
                    secure,
                    &vector,
                )
                .await;
            });
        }
        ["client", "http", mode, url] => {
            let mode = parse_http_mode(mode);
            let url = (*url).to_owned();
            let vector = load_vector();

            LocalRuntime::run(async move {
                match mode {
                    HttpMode::LongPoll => {
                        let prepared =
                            HttpTestClient::prepare_long_poll(url, secure, true, untrusted);
                        let transport = prepared.transport().clone();
                        let _started = run_suite_on_transport(
                            &transport,
                            || prepared.start().expect("start HTTP long-poll"),
                            suite,
                            secure,
                            &vector,
                        )
                        .await;
                    }
                    HttpMode::Events => {
                        let prepared = HttpTestClient::prepare_events(url, secure, true, untrusted);
                        let transport = prepared.transport().clone();
                        let _started = run_suite_on_transport(
                            &transport,
                            || prepared.start().expect("start HTTP events"),
                            suite,
                            secure,
                            &vector,
                        )
                        .await;
                    }
                    HttpMode::Stream => {
                        let prepared = HttpTestClient::prepare_stream(url, secure, true, untrusted);
                        let transport = prepared.transport().clone();
                        let _started = run_suite_on_transport(
                            &transport,
                            || prepared.start().expect("start HTTP stream"),
                            suite,
                            secure,
                            &vector,
                        )
                        .await;
                    }
                }
            });
        }
        ["client", "ws", url] => {
            let url = (*url).to_owned();
            let vector = load_vector();

            LocalRuntime::run(async move {
                let prepared = WebSocketTestClient::prepare(&url, secure, true, untrusted)
                    .await
                    .expect("prepare WS");
                let transport = prepared.transport().clone();
                let _started = run_suite_on_transport(
                    &transport,
                    || prepared.start().expect("start WS"),
                    suite,
                    secure,
                    &vector,
                )
                .await;
            });
        }
        _ => panic!("unsupported actor arguments: {raw:?}"),
    }
}
