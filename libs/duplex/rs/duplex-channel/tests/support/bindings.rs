use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::{
    ChannelOptions, NextMessage, NextNotification, PendingResponse, Responder, WeakChannel,
};
use duplex_client::{Client, ClientChannel};
use duplex_provider::{Provider, ProviderChannel};
use duplex_test_support::fixtures::calculator_client::{self, User, UserChannel, UserRouter};
use duplex_test_support::fixtures::calculator_provider::{
    self, Calculator, CalculatorChannel, CalculatorRouter, LogRef,
};
use duplex_test_support::{Memory, MemoryQueue};

pub struct PendingAdd {
    pub request: calculator_provider::Add,
    pub responder: Responder<i64>,
    pub confirmation: PendingResponse<bool>,
}

#[derive(Clone)]
pub struct ConfirmingCalculator {
    channel: WeakChannel<Calculator, Memory>,
    pub additions: Rc<RefCell<Vec<PendingAdd>>>,
    pub logs: Rc<RefCell<Vec<String>>>,
}

impl ConfirmingCalculator {
    pub fn new(channel: WeakChannel<Calculator, Memory>) -> Self {
        Self {
            channel,
            additions: Rc::default(),
            logs: Rc::default(),
        }
    }

    pub fn upgrade(&self) -> Option<Rc<dyn CalculatorChannel>> {
        Some(Rc::new(ProviderChannel::from(self.channel.upgrade()?)))
    }
}

impl CalculatorRouter for ConfirmingCalculator {
    fn handle_add(
        &self,
        request: calculator_provider::Add,
        responder: Responder<i64>,
        _next: NextMessage<calculator_provider::Add>,
    ) {
        let confirmation = self
            .upgrade()
            .expect("the calculator is attached")
            .send_confirm(&calculator_provider::Confirm {
                question: "add?".into(),
            })
            .expect("the confirmation is sent");

        self.additions.borrow_mut().push(PendingAdd {
            request,
            responder,
            confirmation,
        });
    }

    fn handle_log(
        &self,
        message: LogRef<'_>,
        _next: NextNotification<calculator_provider::Log<'static>>,
    ) {
        self.logs.borrow_mut().push(message.text.to_owned());
    }
}

#[derive(Clone)]
pub struct LoggingUser {
    channel: WeakChannel<User, Memory>,
}

impl LoggingUser {
    pub fn new(channel: WeakChannel<User, Memory>) -> Self {
        Self { channel }
    }

    pub fn upgrade(&self) -> Option<Rc<dyn UserChannel>> {
        Some(Rc::new(ClientChannel::from(self.channel.upgrade()?)))
    }
}

impl UserRouter for LoggingUser {
    fn handle_confirm(
        &self,
        message: calculator_client::Confirm<'static>,
        responder: Responder<bool>,
        _next: NextMessage<calculator_client::Confirm<'static>>,
    ) {
        self.upgrade()
            .expect("the user is attached")
            .send_log(&calculator_client::Log {
                text: message.question,
            })
            .expect("the log notification is sent");
        responder.respond(true);
    }
}

pub struct BindingFixture {
    pub user: ClientChannel<User, Memory>,
    pub calculator: ProviderChannel<Calculator, Memory>,
    pub user_router: LoggingUser,
    pub calculator_router: ConfirmingCalculator,
    pub queue: MemoryQueue,
}

impl BindingFixture {
    pub fn connect() -> Self {
        let (near, far, queue) = Memory::create_transports();
        let mut client = Client::<User, _>::new(&near, ChannelOptions::default());
        let mut provider = Provider::<Calculator, _>::new(&far, ChannelOptions::default());
        let user_router = LoggingUser::new(client.weak_channel());
        let calculator_router = ConfirmingCalculator::new(provider.weak_channel());

        user_router.clone().attach(&mut client);
        calculator_router.clone().attach(&mut provider);

        let calculator = provider.listen().expect("the calculator is attached");
        let user = client.connect().expect("the user is attached");

        queue.deliver();

        Self {
            user,
            calculator,
            user_router,
            calculator_router,
            queue,
        }
    }
}
