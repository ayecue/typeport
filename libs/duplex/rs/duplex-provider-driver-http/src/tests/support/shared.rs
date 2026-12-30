use duplex_core::{Protocol, Role};
use duplex_test_support::fixtures::calculator_provider::Calculation;
use duplex_test_support::frames::{CORE, Frame, Slice, Version};

pub struct CalculatorFixture;

impl CalculatorFixture {
    pub fn open_request() -> Vec<u8> {
        Slice {
            core: CORE,
            channel: Calculation::CHANNEL_ID,
            sender: Role::Client as u8,
            connection: 0,
            frames: vec![Frame::Open {
                id: 7,
                core: Version { major: 2, minor: 0 },
                protocol: Version { major: 1, minor: 1 },
                fingerprint: Calculation::VERSIONS[1].fingerprint,
                payload: Vec::new(),
            }],
        }
        .encode()
    }
}
