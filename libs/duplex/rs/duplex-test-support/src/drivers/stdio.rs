use std::ffi::OsStr;
use std::io;

use duplex_channel::ChannelOptions;
use duplex_client_driver_stream::ClientStream;
use duplex_provider_driver_stream::{ProviderStream, StreamOptions};
use duplex_transport_stream::StreamDriver;
use duplex_transport_worker::process::{Command, PreparedProcess};

use super::calculator::attach_all_providers;
use super::security::TestSecurity;

pub struct StdioTestProvider;

impl StdioTestProvider {
    pub async fn serve(secure: bool, signed_batches: bool) -> io::Result<()> {
        let mut options = StreamOptions::default();

        if secure {
            options = options.with_security(TestSecurity::provider_noise(signed_batches));
        }

        let owner = ProviderStream::prepare_reserved_stdio(options)?;
        let bundle = attach_all_providers(
            owner.transport(),
            ChannelOptions {
                stream_window: Some(8),
                ..ChannelOptions::default()
            },
            secure,
        );
        let _transport = owner.start().expect("stdio provider transport starts");

        bundle.calculator.close_event().await;

        Ok(())
    }
}

pub struct ProcessTestClient;

impl ProcessTestClient {
    pub fn prepare(
        program: impl AsRef<OsStr>,
        args: impl IntoIterator<Item = impl AsRef<OsStr>>,
    ) -> io::Result<PreparedProcess<StreamDriver<ClientStream>>> {
        Command::new(program).add_args(args).prepare(ClientStream)
    }
}
