use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use duplex_test_support::frames::{AliasTable, Frame};
use duplex_transport_worker::process::{Child, ExitFuture};
use tokio::io::AsyncWrite;
use typecast_binary::BinaryReader;

pub struct InputCapture;

impl InputCapture {
    pub fn decode_frames(input: &[u8]) -> Vec<Frame> {
        let mut reader = BinaryReader::new(input);
        let mut aliases = AliasTable::default();
        let mut frames = Vec::new();

        while reader.unread_len() != 0 {
            let length = reader.read_length().unwrap();
            let batch = reader.take(length).unwrap();

            for slice in aliases.read(batch) {
                frames.extend(slice.frames);
            }
        }

        frames
    }
}

#[derive(Default)]
pub struct BusyChild {
    killed: bool,
}

impl Child for BusyChild {
    fn id(&self) -> Option<u32> {
        None
    }

    fn wait(&mut self) -> ExitFuture<'_> {
        Box::pin(async {
            if !self.killed {
                std::future::pending::<()>().await;
            }

            Ok(None)
        })
    }

    fn start_kill(&mut self) -> io::Result<()> {
        self.killed = true;

        Ok(())
    }
}

pub struct BlockedInput;

impl AsyncWrite for BlockedInput {
    fn poll_write(self: Pin<&mut Self>, _: &mut Context<'_>, _: &[u8]) -> Poll<io::Result<usize>> {
        Poll::Pending
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Pending
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Pending
    }
}
