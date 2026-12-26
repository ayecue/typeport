mod channel;
mod exchange;
mod handshake;
mod payload;
mod router;

pub(crate) use channel::Channel;
pub(crate) use exchange::Exchange;
pub(crate) use handshake::Handshake;
use payload::Payload;
pub(crate) use router::Router;

const DUPLEX: &str = "global::Typeport.Duplex";
const TASKS: &str = "global::System.Threading.Tasks";
const TOKEN: &str = "global::System.Threading.CancellationToken";
