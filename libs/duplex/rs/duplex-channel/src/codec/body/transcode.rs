use duplex_transport::Error;
use typecast_binary::BinaryWriter;

pub(crate) type TranscodeFn = fn(&[u8], &mut BinaryWriter) -> Result<(), Error>;

pub(crate) struct PendingBody {
    pub(crate) body: Vec<u8>,
    pub(crate) since: u16,
    pub(crate) transcode: TranscodeFn,
}

impl PendingBody {
    pub(crate) fn write_body(&self, writer: &mut BinaryWriter, newest: u16) -> Result<(), Error> {
        if writer.minor() >= newest {
            writer.write_raw(&self.body);

            return Ok(());
        }

        (self.transcode)(&self.body, writer)
    }
}
