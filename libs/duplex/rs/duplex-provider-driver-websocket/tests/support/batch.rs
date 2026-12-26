use duplex_core::{Protocol, Role};
use duplex_test_support::fixtures::calculator_provider::Calculation;
use duplex_test_support::frames::{Frame, Slice};
use tokio_tungstenite::tungstenite::Message;

pub struct BatchFixture;

impl BatchFixture {
    pub fn encode_calculator(connection: u32, frames: Vec<Frame>) -> Message {
        let slice = Slice {
            core: 1,
            channel: Calculation::CHANNEL_ID,
            sender: Role::Client as u8,
            connection,
            frames,
        };

        Message::Binary(slice.encode().into())
    }
}
