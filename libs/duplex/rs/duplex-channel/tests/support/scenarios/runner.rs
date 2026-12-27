use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::task::Poll;
use std::time::Duration;

use duplex_channel::{
    Channel, ChannelOptions, Health, Limits, PendingResponse, ResponseStream, StreamWriter,
};
use duplex_client::{ClientChannel, ClientState};
use duplex_core::{ConnectionId, HealthCheck, HealthCheckSetting, Role};
use duplex_provider::ProviderChannel;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{
    Calculator, DivisionFailure, Phase, Quotient,
};
use duplex_test_support::fixtures::migration::{CalculationMigration1, Upgrade};
use duplex_test_support::fixtures::{
    CalculatorStreamFixture, Directory, calculator_client, calculator_v2_provider as v2,
    login_client, login_provider, vault_client, vault_provider,
};
use duplex_test_support::frames::{AliasTable, Slice};
use duplex_test_support::future::Executor;
use duplex_test_support::{ManualScheduler, TaskQueue};
use duplex_transport::{Driver, Error, Security, SecurityRole, Transport};
use serde_json::{Value, json};

use super::values::{CalculatorMessage, Result, ScenarioCodec, Subject};
use crate::support::security::SecurityFixture;

#[derive(Clone, Default)]
pub struct Recorder(Rc<RecorderState>);

#[derive(Default)]
struct RecorderState {
    sent_batches: RefCell<Vec<Vec<u8>>>,
    tasks: TaskQueue,
    scheduler: ManualScheduler,
}

impl Recorder {
    fn spawn(&self, future: impl Future<Output = ()> + 'static) {
        self.0.tasks.spawn(future);
    }

    fn run_tasks_once(&self) {
        self.0.scheduler.run_tasks_once();
    }

    fn run_tasks(&self) {
        loop {
            while self.0.tasks.poll() {}

            if !self.0.scheduler.run_task() {
                return;
            }
        }
    }

    pub(crate) fn take_sent_batches(&self) -> Vec<Vec<u8>> {
        self.run_tasks();

        std::mem::take(&mut *self.0.sent_batches.borrow_mut())
    }
}

impl Driver for Recorder {
    type Scheduler = ManualScheduler;

    const CAPABILITIES: duplex_core::Capabilities = duplex_core::Capabilities::DUPLEX;
    const COMPLETION: duplex_transport::CompletionMode =
        duplex_transport::CompletionMode::Untracked;

    fn start(
        &self,
        _: duplex_transport::WeakTransport<Self>,
    ) -> std::result::Result<(), duplex_transport::StartError> {
        Ok(())
    }

    fn transport_name(&self) -> &'static str {
        "memory"
    }

    fn submit(
        &self,
        batch: typecast_stream::OutboundRecord,
        _: u64,
    ) -> duplex_transport::Submission {
        self.0.sent_batches.borrow_mut().push(batch.into_vec());

        duplex_transport::Submission::Untracked
    }

    fn scheduler(&self) -> &ManualScheduler {
        &self.0.scheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        [0; 16]
    }
}

enum Peer {
    Client(ClientChannel<User, Recorder>),
    Provider(ProviderChannel<Calculator, Recorder>),
    V2Calculator(ProviderChannel<v2::Calculator, Recorder>),
    Member(ClientChannel<login_client::Member, Recorder>),
    Service(ProviderChannel<login_provider::Service, Recorder>),
    VaultClient(ClientChannel<vault_client::Asker, Recorder>),
    VaultProvider(ProviderChannel<vault_provider::Keeper, Recorder>),
}

enum RequestState {
    Add(PendingResponse<i64>),
    Divide(PendingResponse<calculator_client::Quotient, calculator_client::DivisionFailure>),
    Confirm(PendingResponse<bool>),
    Whoami(PendingResponse<String>),
    Reveal(PendingResponse<String>),
    Count(CountResponse),
    Sum {
        terms: Option<StreamWriter<(), i64>>,
        sum: PendingResponse<i64>,
    },
    Outcome(Value),
}

struct CountResponse {
    stream: Option<ResponseStream<calculator_client::Phase, u64, u32>>,
    start: Option<Value>,
    items: Vec<Value>,
    end_value: Option<Value>,
}

impl CountResponse {
    fn to_json(&self) -> Value {
        let mut outcome = json!({ "items": self.items });

        if let Some(start) = &self.start {
            outcome["start"] = start.clone();
        }

        if let Some(Value::Object(end_fields)) = &self.end_value {
            for (key, value) in end_fields {
                outcome[key] = value.clone();
            }
        }

        outcome
    }
}

struct Remote {
    _peer: Peer,
    transport: Transport<Recorder>,
    driver: Recorder,
    forge: bool,
}

struct ScenarioBuilder<'a> {
    scenario: &'a Value,
    subject: Subject,
    options: ChannelOptions,
    unhandled_messages: Vec<&'a str>,
    received_messages: Rc<RefCell<Vec<Value>>>,
}

pub struct Scenario {
    peer: Peer,
    neighbour: Option<Peer>,
    remote: Option<Remote>,
    transport: Transport<Recorder>,
    aliases: AliasTable,
    subject: Subject,
    driver: Recorder,
    received_messages: Rc<RefCell<Vec<Value>>>,
    deprecations: Rc<RefCell<Vec<Value>>>,
    requests: BTreeMap<String, RequestState>,
}

macro_rules! on_peer {
    ($peer:expr, $channel:ident => $body:expr) => {
        match $peer {
            Peer::Client($channel) => $body,
            Peer::Provider($channel) => $body,
            Peer::V2Calculator($channel) => $body,
            Peer::Member($channel) => $body,
            Peer::Service($channel) => $body,
            Peer::VaultClient($channel) => $body,
            Peer::VaultProvider($channel) => $body,
        }
    };
}

impl ScenarioBuilder<'_> {
    fn create_channel(
        &self,
        role: Role,
        transport: &Transport<Recorder>,
        driver: &Recorder,
    ) -> Result<Peer> {
        let (options, unhandled_messages, received_messages) = (
            self.options.clone(),
            &self.unhandled_messages,
            &self.received_messages,
        );
        let major = self
            .scenario
            .get("major")
            .and_then(Value::as_u64)
            .unwrap_or(1);

        Ok(match (role, self.subject, major) {
            (Role::Client, Subject::Login, _) => {
                let open = Subject::parse_credentials(&self.scenario["open"])?;
                let channel =
                    duplex_client::Client::<login_client::Member, _>::new(transport, options)
                        .open(&open)
                        .map_err(|error| error.to_string())?;

                Peer::Member(channel)
            }
            (Role::Provider, Subject::Login, _) => {
                let mut channel = duplex_provider::Provider::<login_provider::Service, _>::new(
                    transport, options,
                );

                Scenario::serve_members(&mut channel, unhandled_messages);

                let channel = channel.listen().map_err(|error| error.to_string())?;

                Peer::Service(channel)
            }
            (Role::Client, Subject::Vault, _) => Peer::VaultClient(
                duplex_client::Client::<vault_client::Asker, _>::new(transport, options)
                    .connect()
                    .unwrap(),
            ),
            (Role::Provider, Subject::Vault, _) => {
                let channel =
                    duplex_provider::Provider::<vault_provider::Keeper, _>::new(transport, options)
                        .listen()
                        .unwrap();

                channel.handle(|reveal: vault_provider::Reveal<'static>, response, _next| {
                    response.respond(format!("the {}", reveal.name));
                });

                Peer::VaultProvider(channel)
            }
            (Role::Provider, Subject::Calculator, 2) => {
                let mut channel =
                    duplex_provider::Provider::<v2::Calculator, _>::new(transport, options);

                if self.scenario["migrates"].as_bool().unwrap_or(true) {
                    Upgrade.attach(&mut channel);
                }

                let channel = channel.listen().map_err(|error| error.to_string())?;

                Scenario::handle_calculations_v2(
                    &channel,
                    driver,
                    unhandled_messages,
                    received_messages,
                );

                Peer::V2Calculator(channel)
            }
            (Role::Client, Subject::Calculator, 1) => {
                let channel = duplex_client::Client::<User, _>::new(transport, options)
                    .connect()
                    .unwrap();

                if !unhandled_messages.contains(&"Confirm") {
                    channel.handle(
                        |confirm: calculator_client::Confirm<'static>, response, _next| {
                            response.respond(confirm.question.ends_with('?'));
                        },
                    );
                }

                if !unhandled_messages.contains(&"Progress") {
                    let received_messages = Rc::clone(received_messages);

                    channel.subscribe::<calculator_client::Progress>(move |progress, _next| {
                        received_messages
                            .borrow_mut()
                            .push(CalculatorMessage::to_progress_json(&progress.into_owned()));
                    });
                }

                Peer::Client(channel)
            }
            (Role::Provider, Subject::Calculator, 1) => {
                let channel = duplex_provider::Provider::<Calculator, _>::new(transport, options)
                    .listen()
                    .unwrap();

                Scenario::handle_calculations(
                    &channel,
                    driver,
                    unhandled_messages,
                    received_messages,
                );

                Peer::Provider(channel)
            }
            _ => return Err("no such peer".to_owned()),
        })
    }

    fn create_transport(
        &self,
        role: Role,
        end: &str,
        driver: &Recorder,
    ) -> Result<Transport<Recorder>> {
        let driver = driver.clone();
        let Some(security) = self.scenario.get("security") else {
            return Ok(
                Transport::prepare(driver, duplex_transport::TransportOptions::default())
                    .start()
                    .unwrap(),
            );
        };
        let end = &security[end];
        let role = match role {
            Role::Client => SecurityRole::Initiator,
            Role::Provider => SecurityRole::Responder,
        };
        let mut security = Security::new(role).with_entropy(SecurityFixture::fill_zeros);

        if let Some(identity) = end.get("identity") {
            security = security.with_identity(Self::parse_key(identity)?);
        }

        if let Some(trusts) = end.get("trusts") {
            let keys = trusts
                .as_array()
                .ok_or("no identities")?
                .iter()
                .map(|identity| Self::parse_key(identity).map(Security::derive_public_key))
                .collect::<Result<_>>()?;

            security = security.with_pinned_keys(keys);
        }

        if end["signsBatches"].as_bool().unwrap_or(false) {
            security = security.with_batch_signatures();
        }

        Ok(Transport::prepare_with_security(
            driver,
            security,
            duplex_transport::TransportOptions::default(),
        )
        .start()
        .unwrap())
    }

    fn parse_key(value: &Value) -> Result<[u8; 32]> {
        let byte = value
            .as_u64()
            .and_then(|byte| u8::try_from(byte).ok())
            .ok_or_else(|| format!("no identity {value}"))?;

        Ok([byte; 32])
    }
}

impl Scenario {
    pub fn run(scenario: &Value) -> Result<()> {
        let mut run = Self::start(scenario)?;

        for (index, step) in scenario["steps"]
            .as_array()
            .ok_or("no steps")?
            .iter()
            .enumerate()
        {
            run.step(step)
                .map_err(|error| format!("step {index}, {step}:\n{error}"))?;
        }

        Ok(())
    }

    fn start(scenario: &Value) -> Result<Self> {
        let has_health_check = scenario["healthCheck"].as_bool().unwrap_or(false);
        let limit = |name: &str, default: usize| {
            scenario["limits"][name].as_u64().map_or(default, |limit| {
                usize::try_from(limit).unwrap_or(usize::MAX)
            })
        };
        let options = ChannelOptions {
            health_check: Some(if has_health_check {
                HealthCheckSetting::On(HealthCheck::DEFAULT)
            } else {
                HealthCheckSetting::Off
            }),
            limits: Limits {
                queued_items: limit("queued", Limits::DEFAULT.queued_items),
                pending_items: limit("pending", Limits::DEFAULT.pending_items),
                active_responses: limit("responding", Limits::DEFAULT.active_responses),
                incoming_items: limit("waiting", Limits::DEFAULT.incoming_items),
            },
            max_message: scenario["limits"]["message"]
                .as_u64()
                .and_then(|message_limit| u32::try_from(message_limit).ok()),
            stream_window: scenario["streamWindow"]
                .as_u64()
                .and_then(|window| u32::try_from(window).ok()),
            skip_validation: scenario["unvalidated"].as_bool().unwrap_or(false),
            ..ChannelOptions::default()
        };
        let build = ScenarioBuilder {
            scenario,
            subject: Subject::from_scenario(scenario)?,
            options,
            unhandled_messages: scenario["unhandled"]
                .as_array()
                .map(|names| names.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default(),
            received_messages: Rc::new(RefCell::new(Vec::new())),
        };
        let role = match scenario["peer"].as_str() {
            Some("client") => Role::Client,
            Some("provider") => Role::Provider,
            _ => return Err("no such peer".to_owned()),
        };
        let driver = Recorder::default();
        let transport = build.create_transport(role, "channel", &driver)?;
        let peer = build.create_channel(role, &transport, &driver)?;
        let neighbour = match scenario["neighbour"].as_bool() {
            Some(true) => Some(build.create_channel(Self::opposite(role), &transport, &driver)?),
            _ => None,
        };
        let remote = match scenario.get("security") {
            Some(_) => {
                let driver = Recorder::default();
                let remote_role = Self::opposite(role);
                let transport = build.create_transport(remote_role, "remote", &driver)?;
                let remote = ScenarioBuilder {
                    scenario,
                    subject: build.subject,
                    options: build.options,
                    unhandled_messages: build.unhandled_messages.clone(),
                    received_messages: Rc::default(),
                };
                let peer = remote.create_channel(remote_role, &transport, &driver)?;

                Some(Remote {
                    _peer: peer,
                    transport,
                    driver,
                    forge: false,
                })
            }
            None => None,
        };

        driver.run_tasks_once();
        if let Some(remote) = &remote {
            remote.driver.run_tasks_once();
        }

        let deprecations = Rc::new(RefCell::new(Vec::new()));

        {
            let deprecations = Rc::clone(&deprecations);

            on_peer!(&peer, channel => channel.subscribe_ack(move |active| {
                if let Some((version, note)) = active.deprecation() {
                    deprecations.borrow_mut().push(json!({
                        "version": format!("{}.{}", version.major, version.minor),
                        "note": note,
                    }));
                }
            }));
        }

        let mut run = Self {
            peer,
            neighbour,
            remote,
            transport,
            aliases: AliasTable::default(),
            subject: build.subject,
            driver,
            received_messages: build.received_messages,
            deprecations,
            requests: BTreeMap::new(),
        };

        if scenario["connected"].as_bool().unwrap_or(false) {
            run.connect()?;
        }

        Ok(run)
    }

    fn handle_calculations(
        channel: &Channel<Calculator, Recorder>,
        driver: &Recorder,
        unhandled_messages: &[&str],
        received_messages: &Rc<RefCell<Vec<Value>>>,
    ) {
        use duplex_test_support::fixtures::calculator_provider::{Add, Count, Divide, Log, Sum};

        if !unhandled_messages.contains(&"Count") {
            let driver = driver.clone();

            channel.handle(move |count: Count, responder, _next| {
                driver.spawn(CalculatorStreamFixture::count_to(
                    count.to,
                    Phase::Active,
                    responder,
                ));
            });
        }

        if !unhandled_messages.contains(&"Sum") {
            let driver = driver.clone();

            channel.handle(move |_: Sum, stream, _next| {
                driver.spawn(CalculatorStreamFixture::sum_terms(stream));
            });
        }

        if !unhandled_messages.contains(&"Log") {
            let received_messages = Rc::clone(received_messages);

            channel.subscribe::<Log>(move |log, _next| {
                received_messages
                    .borrow_mut()
                    .push(json!({ "Log": { "text": log.text } }));
            });
        }

        if !unhandled_messages.contains(&"Add") {
            channel.handle(|add: Add, response, _next| response.respond(add.a + add.b));
        }

        if !unhandled_messages.contains(&"Divide") {
            channel.handle(|divide: Divide, response, _next| {
                if divide.divisor == 0 {
                    response.fail(DivisionFailure::ByZero);

                    return;
                }

                let value = divide.dividend / divide.divisor;
                let remainder = divide.dividend % divide.divisor;

                response.respond(if remainder == 0 {
                    Quotient::Exact { value }
                } else {
                    Quotient::WithRemainder { value, remainder }
                });
            });
        }
    }

    fn serve_members(
        channel: &mut duplex_provider::Provider<login_provider::Service, Recorder>,
        unhandled_messages: &[&str],
    ) {
        if !unhandled_messages.contains(&"Open") {
            channel.handle_connect(Directory::sign_in);
        }

        if !unhandled_messages.contains(&"Whoami") {
            channel.handle(|_: login_provider::Whoami, response, _next| {
                response.respond("ada".to_owned());
            });
        }
    }

    fn handle_calculations_v2(
        channel: &Channel<v2::Calculator, Recorder>,
        driver: &Recorder,
        unhandled_messages: &[&str],
        received_messages: &Rc<RefCell<Vec<Value>>>,
    ) {
        if !unhandled_messages.contains(&"Count") {
            let driver = driver.clone();

            channel.handle(move |count: v2::Count, responder, _next| {
                driver.spawn(CalculatorStreamFixture::count_to(
                    count.to,
                    v2::Phase::Active,
                    responder,
                ));
            });
        }

        if !unhandled_messages.contains(&"Sum") {
            let driver = driver.clone();

            channel.handle(move |_: v2::Sum, stream, _next| {
                driver.spawn(CalculatorStreamFixture::sum_terms(stream));
            });
        }

        if !unhandled_messages.contains(&"Log") {
            let received_messages = Rc::clone(received_messages);

            channel.subscribe::<v2::Log>(move |log, _next| {
                received_messages
                    .borrow_mut()
                    .push(json!({ "Log": { "text": log.text } }));
            });
        }

        if !unhandled_messages.contains(&"Add") {
            channel.handle(|add: v2::Add<'static>, response, _next| {
                response.respond(add.terms.iter().sum());
            });
        }

        if !unhandled_messages.contains(&"Divide") {
            channel.handle(|divide: v2::Divide, response, _next| {
                if divide.divisor == 0 {
                    response.fail(v2::DivisionFailure::ByZero);

                    return;
                }

                let value = divide.dividend / divide.divisor;
                let remainder = divide.dividend % divide.divisor;

                response.respond(if remainder == 0 {
                    v2::Quotient::Exact { value }
                } else {
                    v2::Quotient::WithRemainder { value, remainder }
                });
            });
        }
    }

    fn role(&self) -> Role {
        match self.peer {
            Peer::Client(_) | Peer::Member(_) | Peer::VaultClient(_) => Role::Client,
            Peer::Provider(_)
            | Peer::V2Calculator(_)
            | Peer::Service(_)
            | Peer::VaultProvider(_) => Role::Provider,
        }
    }

    fn remote_role(&self) -> Role {
        Self::opposite(self.role())
    }

    fn opposite(role: Role) -> Role {
        match role {
            Role::Client => Role::Provider,
            Role::Provider => Role::Client,
        }
    }

    fn connect(&mut self) -> Result<()> {
        if self.remote.is_some() {
            self.relay_batches();

            return match on_peer!(&self.peer, channel => channel.connection()) {
                Some(_) => Ok(()),
                None => Err("didn't connect".to_owned()),
            };
        }

        self.discard_sent_batches();

        let frames = match (self.role(), self.subject) {
            (Role::Client, Subject::Login) => json!([{
                "Ack": { "id": 0, "connection": 1, "payload": { "greeting": "hello, ada" } }
            }]),
            (Role::Provider, Subject::Login) => json!([{
                "Open": { "id": 0, "payload": { "user": "ada", "token": "t0k" } }
            }]),
            (Role::Client, _) => json!([{ "Ack": { "id": 0, "connection": 1 } }]),
            (Role::Provider, _) => json!([{ "Open": { "id": 0 } }]),
        };

        self.receive(&json!({ "connection": 0, "frames": frames }))?;
        self.connect_neighbour()?;
        self.discard_sent_batches();

        match on_peer!(&self.peer, channel => channel.connection()) {
            Some(_) => Ok(()),
            None => Err("didn't connect".to_owned()),
        }
    }

    fn connect_neighbour(&self) -> Result<()> {
        let Some(neighbour) = &self.neighbour else {
            return Ok(());
        };
        let frames = match self.role() {
            Role::Client => json!([{ "Open": { "id": 0 } }]),
            Role::Provider => json!([{ "Ack": { "id": 0, "connection": 1 } }]),
        };
        let from = match self.role() {
            Role::Client => "client",
            Role::Provider => "provider",
        };

        self.receive(&json!({ "connection": 0, "from": from, "frames": frames }))?;

        match on_peer!(neighbour, channel => channel.connection()) {
            Some(_) => Ok(()),
            None => Err("the neighbour didn't connect".to_owned()),
        }
    }

    fn relay_batches(&mut self) {
        let Some(remote) = &mut self.remote else {
            return;
        };

        loop {
            let sent_batches = self.driver.take_sent_batches();

            for batch in &sent_batches {
                remote.transport.downgrade().receive(batch.clone());
            }

            let mut returned_batches = remote.driver.take_sent_batches();

            if remote.forge
                && let Some(last) = returned_batches
                    .first_mut()
                    .and_then(|batch| batch.last_mut())
            {
                *last ^= 1;
                remote.forge = false;
            }

            for batch in &returned_batches {
                self.transport.downgrade().receive(batch.clone());
            }

            if sent_batches.is_empty() && returned_batches.is_empty() {
                return;
            }
        }
    }

    fn discard_sent_batches(&mut self) {
        for batch in self.driver.take_sent_batches() {
            self.aliases.read(&batch);
        }
    }

    fn receive(&self, value: &Value) -> Result<()> {
        let bytes = ScenarioCodec::encode_batch(value, self.remote_role(), self.subject)?;

        self.transport.downgrade().receive(bytes);

        Ok(())
    }

    fn step(&mut self, step: &Value) -> Result<()> {
        if let Some(value) = step.get("receive") {
            return self.receive(value);
        }

        if let Some(message) = step.get("send") {
            let Some(name) = step.get("as") else {
                return self.notify(message, step.get("fails"));
            };
            let name = name.as_str().ok_or("no name")?.to_owned();
            let request_state = self.request(message)?;

            self.requests.insert(name, request_state);

            return Ok(());
        }

        if let Some(count) = step.get("take") {
            let name = step["of"].as_str().ok_or("no name")?;

            return self.take(name, count.as_u64().ok_or("no count")?);
        }

        if let Some(name) = step.get("drop") {
            let name = name.as_str().ok_or("no name")?;

            self.requests
                .remove(name)
                .ok_or_else(|| format!("no message `{name}`"))?;

            return Ok(());
        }

        if let Some(item) = step.get("item") {
            let name = step["into"].as_str().ok_or("no name")?;

            return self.send_item(name, item);
        }

        if let Some(name) = step.get("end") {
            let name = name.as_str().ok_or("no name")?;
            let Some(RequestState::Sum { terms, .. }) = self.requests.get_mut(name) else {
                return Err(format!("`{name}` streams nothing"));
            };
            let terms = terms.take().ok_or("the stream ended")?;

            return match Executor::poll(&mut pin!(terms.finish())) {
                Poll::Ready(end_result) => end_result.map_err(|error| error.to_string()),
                Poll::Pending => Err("the message wasn't sent".to_owned()),
            };
        }

        if let Some(checks) = step.get("check") {
            for _ in 0..checks.as_u64().ok_or("no count")? {
                on_peer!(&self.peer, channel => channel.check());
            }

            return Ok(());
        }

        if let Some(reason) = step.get("close") {
            let reason = ScenarioCodec::parse_error_code(reason)?;

            on_peer!(&self.peer, channel => channel.close(reason));

            return Ok(());
        }

        if step.get("forge").is_some() {
            let remote = self
                .remote
                .as_mut()
                .ok_or("no remote channel to forge for")?;

            remote.forge = true;

            return Ok(());
        }

        if let Some(wait) = step.get("wait") {
            let wait = wait.as_u64().ok_or("no milliseconds")?;

            self.driver.0.scheduler.advance(Duration::from_millis(wait));

            return Ok(());
        }

        if step.get("disconnect").is_some() {
            self.transport.downgrade().handle_disconnect();

            return Ok(());
        }

        if let Some(expectation) = step.get("expect") {
            return self.expect(expectation);
        }

        Err("no step".to_owned())
    }

    fn notify(&self, message: &Value, fails: Option<&Value>) -> Result<()> {
        let send_result = match (&self.peer, CalculatorMessage::from_value(message)?) {
            (Peer::Client(channel), CalculatorMessage::Log(log)) => channel.send(&log),
            (Peer::Client(channel), CalculatorMessage::Reset(reset)) => channel.send(&reset),
            (Peer::Provider(channel), CalculatorMessage::Progress(progress)) => {
                channel.send(&progress)
            }
            (Peer::V2Calculator(channel), CalculatorMessage::Progress(progress)) => {
                channel.send(&Self::to_v2_progress(&progress))
            }
            _ => return Err(format!("the peer doesn't send {message}")),
        };
        let outcome = match send_result {
            Ok(()) => None,
            Err(error) => Some(Self::to_error_json(&error)),
        };

        match (outcome, fails) {
            (None, None) => Ok(()),
            (Some(outcome), Some(fails)) if outcome == *fails => Ok(()),
            (outcome, fails) => Err(format!("notified: {outcome:?}, expected {fails:?}")),
        }
    }

    fn to_v2_progress(
        progress: &duplex_test_support::fixtures::calculator_provider::Progress<'static>,
    ) -> v2::Progress<'static> {
        let phase = match progress.phase {
            duplex_test_support::fixtures::calculator_provider::Phase::Pending => {
                v2::Phase::Pending
            }
            duplex_test_support::fixtures::calculator_provider::Phase::Active => v2::Phase::Active,
            duplex_test_support::fixtures::calculator_provider::Phase::Final => v2::Phase::Final,
        };

        v2::Progress {
            phase,
            done_share: None,
            steps: Vec::new().into(),
            counts: BTreeMap::new(),
            note: None,
            eta: progress.eta,
        }
    }

    fn request(&self, message: &Value) -> Result<RequestState> {
        fn create_request<T>(
            send_result: std::result::Result<T, Error>,
            wrap: impl FnOnce(T) -> RequestState,
        ) -> RequestState {
            match send_result {
                Ok(send_result) => wrap(send_result),
                Err(error) => RequestState::Outcome(Scenario::to_error_json(&error)),
            }
        }

        if let Peer::VaultClient(channel) = &self.peer {
            let (name, fields) = ScenarioCodec::parse_entry(message)?;

            return match name {
                "Reveal" => Ok(create_request(
                    channel.send(&vault_client::Reveal {
                        name: fields["name"].as_str().ok_or("no name")?.to_owned().into(),
                    }),
                    RequestState::Reveal,
                )),
                _ => Err(format!("the peer doesn't send {message}")),
            };
        }

        if let Peer::Member(channel) = &self.peer {
            return match ScenarioCodec::parse_entry(message)?.0 {
                "Whoami" => Ok(create_request(
                    channel.send(&login_client::Whoami {}),
                    RequestState::Whoami,
                )),
                _ => Err(format!("the peer doesn't send {message}")),
            };
        }

        Ok(
            match (&self.peer, CalculatorMessage::from_value(message)?) {
                (Peer::Client(channel), CalculatorMessage::Add(add)) => {
                    create_request(channel.send(&add), RequestState::Add)
                }
                (Peer::Client(channel), CalculatorMessage::Divide(divide)) => {
                    create_request(channel.send(&divide), RequestState::Divide)
                }
                (Peer::Client(channel), CalculatorMessage::Count(count)) => {
                    create_request(channel.send(&count), |stream| {
                        RequestState::Count(CountResponse {
                            stream: Some(stream),
                            start: None,
                            items: Vec::new(),
                            end_value: None,
                        })
                    })
                }
                (Peer::Client(channel), CalculatorMessage::Sum(sum)) => {
                    create_request(channel.send(&sum), |(terms, sum)| RequestState::Sum {
                        terms: Some(terms),
                        sum,
                    })
                }
                (Peer::Provider(channel), CalculatorMessage::Confirm(confirm)) => {
                    create_request(channel.send(&confirm), RequestState::Confirm)
                }
                (Peer::V2Calculator(channel), CalculatorMessage::Confirm(confirm)) => {
                    create_request(
                        channel.send(&v2::Confirm {
                            question: confirm.question,
                        }),
                        RequestState::Confirm,
                    )
                }
                _ => return Err(format!("the peer doesn't send {message}")),
            },
        )
    }

    fn take(&mut self, name: &str, count: u64) -> Result<()> {
        let Some(RequestState::Count(count_response)) = self.requests.get_mut(name) else {
            return Err(format!("`{name}` is no stream"));
        };
        let stream = count_response.stream.as_mut().ok_or("the stream ended")?;

        if count_response.start.is_none() {
            let start_poll = Executor::poll(&mut pin!(stream.start()));

            match start_poll {
                Poll::Ready(Ok(phase)) => {
                    count_response.start = Some(ScenarioCodec::to_phase_json(phase));
                }
                Poll::Ready(Err(error)) => {
                    count_response.end_value = Some(Self::to_error_json(&error));
                    count_response.stream = None;

                    return Ok(());
                }
                Poll::Pending => return Err("the stream hasn't started".to_owned()),
            }
        }

        for _ in 0..count {
            let Some(stream) = count_response.stream.as_mut() else {
                return Err("the stream ended".to_owned());
            };
            let next = Executor::poll(&mut pin!(stream.next()));

            match next {
                Poll::Ready(Some(Ok(item))) => count_response.items.push(json!(item)),
                Poll::Ready(Some(Err(error))) => {
                    count_response.end_value = Some(Self::to_error_json(&error));
                    count_response.stream = None;
                }
                Poll::Ready(None) => {
                    let stream = count_response.stream.take().ok_or("the stream ended")?;

                    count_response.end_value =
                        Some(match Executor::poll(&mut pin!(stream.end())) {
                            Poll::Ready(Ok(sum)) => json!({ "end": sum }),
                            Poll::Ready(Err(error)) => Self::to_error_json(&error),
                            Poll::Pending => return Err("the stream didn't end".to_owned()),
                        });
                }
                Poll::Pending => return Err(format!("no item {} yet", count_response.items.len())),
            }
        }

        Ok(())
    }

    fn send_item(&mut self, name: &str, item: &Value) -> Result<()> {
        let Some(RequestState::Sum {
            terms: Some(terms), ..
        }) = self.requests.get_mut(name)
        else {
            return Err(format!("`{name}` streams nothing"));
        };
        let term = item["Sum"].as_i64().ok_or("no term")?;

        match Executor::poll(&mut pin!(terms.send(&term))) {
            Poll::Ready(Ok(())) => Ok(()),
            Poll::Ready(Err(error)) => Err(error.to_string()),
            Poll::Pending => Err("the stream waits for credit".to_owned()),
        }
    }

    fn to_error_json<F: std::fmt::Debug>(error: &Error<F>) -> Value {
        match error {
            Error::Failure(failure) => json!({ "failed": format!("{failure:?}") }),
            Error::Rejection(code) => json!({ "rejected": format!("{code:?}") }),
            Error::ChannelEnd(code) => json!({ "closed": format!("{code:?}") }),
            Error::Encode(failure) => json!({ "error": failure.to_string() }),
            Error::Decode(failure) => json!({ "error": failure.to_string() }),
            Error::Invalid(violation) => json!({
                "invalid": { "path": violation.path, "requirement": format!("{:?}", violation.requirement) }
            }),
            Error::Unavailable => json!("unsupported"),
        }
    }

    fn poll_outcome<V, F: std::fmt::Debug>(
        reply: &mut PendingResponse<V, F>,
        value: impl Fn(V) -> Value,
    ) -> Option<Value>
    where
        PendingResponse<V, F>: std::future::Future<Output = std::result::Result<V, Error<F>>>,
    {
        match Executor::poll(reply) {
            Poll::Pending => None,
            Poll::Ready(Ok(response)) => Some(json!({ "response": value(response) })),
            Poll::Ready(Err(error)) => Some(Self::to_error_json(&error)),
        }
    }

    fn resolve_outcome(&mut self, name: &str) -> Result<Value> {
        let request_state = self
            .requests
            .get_mut(name)
            .ok_or_else(|| format!("no message `{name}`"))?;
        let outcome = match request_state {
            RequestState::Outcome(outcome) => return Ok(outcome.clone()),
            RequestState::Add(reply) => Self::poll_outcome(reply, |sum| json!(sum)),
            RequestState::Divide(reply) => {
                Self::poll_outcome(reply, |quotient| ScenarioCodec::to_quotient_json(&quotient))
            }
            RequestState::Confirm(reply) => {
                Self::poll_outcome(reply, |confirmation| json!(confirmation))
            }
            RequestState::Whoami(reply) | RequestState::Reveal(reply) => {
                Self::poll_outcome(reply, |text| json!(text))
            }
            RequestState::Sum { sum, .. } => Self::poll_outcome(sum, |sum| json!(sum)),
            RequestState::Count(count_response) => return Ok(count_response.to_json()),
        };

        Ok(match outcome {
            Some(outcome) => {
                *request_state = RequestState::Outcome(outcome.clone());

                outcome
            }
            None => json!("pending"),
        })
    }

    fn expect(&mut self, expectation: &Value) -> Result<()> {
        self.driver.run_tasks();
        self.relay_batches();

        let mut failures = Vec::new();

        if let Some(expected_batches) = expectation.get("sent") {
            if self.remote.is_some() {
                return Err("what a secure transport sends can't be read".to_owned());
            }

            let expected_slices: Vec<Slice> = expected_batches
                .as_array()
                .ok_or("no batches")?
                .iter()
                .map(|value| {
                    ScenarioCodec::encode_batch(value, self.role(), self.subject)
                        .map(|bytes| Slice::decode(&bytes))
                })
                .collect::<Result<_>>()?;
            let actual: Vec<Slice> = self
                .driver
                .take_sent_batches()
                .iter()
                .flat_map(|bytes| self.aliases.read(bytes))
                .collect();

            if actual != expected_slices {
                failures.push(format!("sent {actual:#?}\nexpected {expected_slices:#?}"));
            }
        }

        if let Some(expected_messages) = expectation.get("received") {
            let actual = Value::Array(std::mem::take(&mut *self.received_messages.borrow_mut()));

            if actual != *expected_messages {
                failures.push(format!("received {actual}, expected {expected_messages}"));
            }
        }

        if let Some(expected_outcomes) = expectation.get("settled") {
            for (name, expected_value) in expected_outcomes.as_object().ok_or("no requests")? {
                let actual = self.resolve_outcome(name)?;

                if actual != *expected_value {
                    failures.push(format!(
                        "`{name}` settled {actual}, expected {expected_value}"
                    ));
                }
            }
        }

        if let Some(health) = expectation.get("health") {
            let actual = match on_peer!(&self.peer, channel => channel.health()) {
                Health::Healthy => "healthy",
                Health::Unhealthy => "unhealthy",
            };

            if health.as_str() != Some(actual) {
                failures.push(format!("health {actual}, expected {health}"));
            }
        }

        if let Some(expected_deprecations) = expectation.get("deprecated") {
            let actual = Value::Array(std::mem::take(&mut *self.deprecations.borrow_mut()));

            if actual != *expected_deprecations {
                failures.push(format!(
                    "deprecated {actual}, expected {expected_deprecations}"
                ));
            }
        }

        if let Some(version) = expectation.get("version") {
            let actual = on_peer!(&self.peer, channel => channel.version())
                .map_or(Value::Null, |version| {
                    json!(format!("{}.{}", version.major, version.minor))
                });

            if actual != *version {
                failures.push(format!("version {actual}, expected {version}"));
            }
        }

        if let Some(connection) = expectation.get("connection") {
            let actual = json!(
                on_peer!(&self.peer, channel => channel.connection().map(ConnectionId::value))
            );

            if actual != *connection {
                failures.push(format!("connection {actual}, expected {connection}"));
            }
        }

        if let Some(ack) = expectation.get("ack") {
            let actual = match &self.peer {
                Peer::Member(channel) => match channel.state() {
                    ClientState::Active(active) => active
                        .ack()
                        .map_or(Value::Null, |ack| json!({ "greeting": ack.greeting })),
                    _ => Value::Null,
                },
                _ => Value::Null,
            };

            if actual != *ack {
                failures.push(format!("ack {actual}, expected {ack}"));
            }
        }

        if let Some(refusal) = expectation.get("refusal") {
            let actual = match &self.peer {
                Peer::Member(channel) => match channel.state() {
                    ClientState::Failure(failure) => failure
                        .refusal()
                        .copied()
                        .map_or(Value::Null, Subject::to_denial_json),
                    _ => Value::Null,
                },
                _ => Value::Null,
            };

            if actual != *refusal {
                failures.push(format!("refusal {actual}, expected {refusal}"));
            }
        }

        if let Some(expected_close) = expectation.get("closed") {
            let actual = on_peer!(&self.peer, channel => channel.close_reason())
                .map_or(Value::Null, |code| json!(format!("{code:?}")));

            if actual != *expected_close {
                failures.push(format!("closed {actual}, expected {expected_close}"));
            }
        }

        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("\n"))
        }
    }
}
