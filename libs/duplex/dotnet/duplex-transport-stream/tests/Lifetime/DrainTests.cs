using Typeport.Duplex.IO.Stream.Tests.Support;
using Typeport.Duplex.IO.Stream.Tests.Support.Streams;
using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests.Lifetime;

public class DrainTests
{
    [Theory]
    [InlineData(false, false)]
    [InlineData(false, true)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public void should_finish_the_submitted_record_when_the_reader_stops(bool eof, bool stopHub)
    {
        var hub = new Hub();
        var stream = new DrainStream(eof ? [] : Enclose([3]));
        using var driver = StreamDriver.CreateFromStream(stream, BothRoles);
        var receiver = new RecordingReceiver(hub);
        var cancellation = TestContext.Current.CancellationToken;
        byte[] record = [34, 76, 151, 134];
        try
        {
            driver.Start(receiver);
            Assert.True(stream.ReadStarted.Wait(WaitLimit, cancellation));
            ((IReadControl)driver).PauseReading();
            Assert.Equal(SubmissionKind.Pending, driver.Submit(record, 17).Kind);
            Assert.True(stream.WriteStarted.Wait(WaitLimit, cancellation));
            if (stopHub)
                Assert.True(hub.StopAsync(() => { }).IsCompletedSuccessfully);
            else
                driver.Dispose();
            driver.Dispose();
            stream.ReadRelease.Set();
            Assert.True(stream.Reader.Join(WaitLimit));
            Assert.False(stream.Closed.IsSet);
            Assert.Equal(record.Length, driver.QueuedBytes);

            stream.WriteRelease.Set();
            Assert.True(stream.Closed.Wait(WaitLimit, cancellation));
            Assert.Equal(Enclose(record), stream.ToArray());
            Assert.Equal(0, driver.QueuedBytes);
            if (!stopHub)
            {
                hub.RunReadyWork();
                Assert.Equal(["disconnect"], receiver.Events);
            }
        }
        finally
        {
            stream.ReadRelease.Set();
            stream.WriteRelease.Set();
            driver.Abort();
        }
    }
}
