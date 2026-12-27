#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[allow(clippy::missing_errors_doc, reason = "standalone codec functions share typecast_binary::Error")]
#[path = "codec.generated.rs"]
pub mod codec;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "definition.generated.rs"]
pub mod definition;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "integrated.generated.rs"]
pub mod integrated;
pub mod sample;
