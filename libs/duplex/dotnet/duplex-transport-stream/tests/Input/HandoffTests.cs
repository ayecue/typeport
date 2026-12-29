using Typeport.Duplex.IO.Stream.Tests.Support;
using Typeport.Duplex.IO.Stream.Tests.Support.Streams;
using static Typeport.Duplex.IO.Stream.Tests.Support.Input.HandoffSetup;
using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests.Input;

public class HandoffTests
{
    [Theory]
    [InlineData(1024, MaxRecords)]
    [InlineData(ReadBytes, 4)]
    [InlineData(ReadBytes + 1, 3)]
    [InlineData(MaxBytes, 1)]
    [InlineData(MaxBytes + 1, 1)]
    public void should_bound_the_records_of_a_paused_hub(int length, int postedCount)
    {
        var hub = new Hub();
        var security = new RecordingSecurity();
        const int recordCount = 100;
        using var stream = new SuppliedStream(EncloseRecords(recordCount, length));
        using var driver = new StreamConnection(hub, stream, security);
        driver.Start();
        Thread.Sleep(SettleTime);
        // The accepted records, one waiting in the framing buffer, and one read.
        Assert.InRange(stream.ReadBytes, 1, ((postedCount + 1) * (length + 4)) + ReadBytes);

        RunUntil(hub, () => security.Received.Count == recordCount);

        Assert.All(security.Received, record => Assert.Equal(length, record.Length));
        Assert.Equal(
            Enumerable.Range(0, recordCount).Select(index => (byte)index),
            security.Received.Select(record => record[0])
        );
    }

    [Theory]
    [InlineData(100_000)]
    [InlineData(200_000)]
    [InlineData(MaxBytes - 1)]
    public void should_count_the_incomplete_record_toward_the_limit(int length)
    {
        var hub = new Hub();
        var security = new RecordingSecurity();
        const int recordCount = 20;
        using var stream = new SuppliedStream(EncloseRecords(recordCount, length));
        using var driver = new StreamConnection(hub, stream, security);
        driver.Start();
        Thread.Sleep(SettleTime);

        // The last read starts below the limit. The gate doesn't count the headers of the posted records.
        Assert.InRange(stream.ReadBytes, 1, MaxBytes + ReadBytes + (MaxRecords * 4));
        RunUntil(hub, () => security.Received.Count == recordCount);
    }

    [Fact]
    public void should_receive_the_records_of_one_read_in_one_turn()
    {
        var hub = new Hub();
        var security = new RecordingSecurity();
        using var stream = new SuppliedStream(EncloseRecords(5, 16));
        using var driver = new StreamConnection(hub, stream, security);
        driver.Start();
        Thread.Sleep(SettleTime);

        hub.RunReadyWork();

        Assert.Equal(5, security.Received.Count);
    }

    [Fact]
    public void should_keep_a_pause_while_the_hub_releases_records()
    {
        var hub = new Hub();
        var security = new RecordingSecurity();
        using var stream = new SuppliedStream(EncloseRecords(20, 16));
        using var driver = new StreamConnection(hub, stream, security);
        driver.Start();
        Thread.Sleep(SettleTime);
        ((IReadControl)driver.Driver).PauseReading();

        hub.RunReadyWork();
        Thread.Sleep(SettleTime);
        Assert.False(hub.RunReadyWork());
        Assert.Equal(MaxRecords, security.Received.Count);

        ((IReadControl)driver.Driver).ResumeReading();
        RunUntil(hub, () => security.Received.Count == 20);
    }

    [Theory]
    [InlineData(typeof(ApplicationException))]
    [InlineData(typeof(InvalidOperationException))]
    [InlineData(typeof(IOException))]
    [InlineData(typeof(TimeoutException))]
    public void should_pass_on_the_exception_of_a_receiver_and_release_its_record(Type errorType)
    {
        var hub = new Hub();
        var error = (Exception)Activator.CreateInstance(errorType)!;
        using var stream = new SuppliedStream(EncloseRecords(20, 16));
        using var driver = StreamDriver.CreateFromStream(stream, BothRoles);
        var receiver = new RecordingReceiver(hub) { OnReceive = () => throw error };
        driver.Start(receiver);

        var errorCount = 0;
        var hasReceivedAll = SpinWait.SpinUntil(
            () =>
            {
                if (Record.Exception(() => hub.RunReadyWork()) == error)
                    errorCount++;
                return receiver.Events.Count == 20;
            },
            WaitLimit
        );
        Assert.True(hasReceivedAll);
        Assert.Equal(20, errorCount);
        Assert.All(receiver.Events, entry => Assert.Equal("receive 16", entry));
    }

    [Fact]
    public void should_end_the_transport_when_security_throws_during_receive()
    {
        var hub = new Hub();
        var security = new RecordingSecurity();
        var error = new IOException();
        using var stream = new SuppliedStream(EncloseRecords(20, 16));
        using var driver = new StreamConnection(hub, stream, security);
        security.OnReceive = () => throw error;
        driver.Start();

        Assert.Same(
            error,
            Record.Exception(() => RunUntil(hub, () => driver.Transport.EndReason != null))
        );
        hub.RunReadyWork();
        Assert.Equal(ErrorCode.Insecure, driver.Transport.EndReason);
        Assert.Single(security.Received);
    }

    [Fact]
    public void should_receive_every_record_before_the_disconnect()
    {
        var hub = new Hub();
        var security = new RecordingSecurity();
        using var stream = new SuppliedStream(EncloseRecords(20, 16));
        using var driver = new StreamConnection(hub, stream, security);
        var receivedCount = -1;
        driver.Transport.OnShutdown += () => receivedCount = security.Received.Count;
        stream.End();
        driver.Start();

        RunUntil(hub, () => receivedCount >= 0);

        Assert.Equal(20, receivedCount);
    }
}
