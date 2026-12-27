use duplex_core::ErrorCode;
use duplex_tokio::ReadGate;
use duplex_transport::{DriverCapabilities, FailureCategory, WeakTransport};
use tokio::io::{AsyncRead, AsyncReadExt};
use typecast_binary::LengthEnvelope;
use typecast_stream::RecordStream;

use super::guard::Task;
use crate::{StreamDriver, StreamFamily};

impl<R: DriverCapabilities<TransportKind = StreamFamily>> StreamDriver<R> {
    pub(in crate::driver) async fn read(
        mut reader: impl AsyncRead + Unpin,
        gate: ReadGate,
        transport: WeakTransport<Self>,
    ) {
        let _task = Task(&transport);
        let mut stream = RecordStream::<LengthEnvelope>::default();
        let failure = 'reading: loop {
            gate.wait().await;

            let result = reader.read(stream.prepare_read_target()).await;

            // A relay can suspend input while the read is awaiting bytes.
            gate.wait().await;

            let mut bytes_read = match result {
                Ok(0) if stream.unread_bytes() == 0 => {
                    transport.handle_end_of_stream();

                    return;
                }
                Ok(0) => break FailureCategory::Framing,
                Err(_) => break FailureCategory::Read,
                Ok(count) => count,
            };

            loop {
                match stream.read_while(bytes_read, |batch| {
                    transport.receive(batch);

                    !gate.is_paused()
                }) {
                    Ok(true) => break,
                    Ok(false) => {
                        gate.wait().await;
                        bytes_read = 0;
                    }
                    Err(_) => break 'reading FailureCategory::Framing,
                }
            }
        };

        transport.handle_failure(ErrorCode::ConnectionLoss, failure);
    }
}
