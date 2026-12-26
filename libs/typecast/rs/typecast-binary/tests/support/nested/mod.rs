#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[expect(clippy::trivially_copy_pass_by_ref, reason = "codecs take every value by reference")]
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
