using Typeport.Duplex.IO.Stream.Tests.Support;
using Typeport.Duplex.IO.Stream.Tests.Support.Input;
using Typeport.Duplex.IO.Stream.Tests.Support.Streams;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Stream.Read;
using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests.Input;

using Provider = Typeport.Duplex.TestSupport.Calculator.Provider;

public class PeerCloseTests
{
    [Theory]
    [InlineData(false, false)]
    [InlineData(false, true)]
    [InlineData(true, false)]
    public void should_dispatch_progress_before_peer_close_only_at_clean_eof(
        bool abort,
        bool truncated
    )
    {
        var hub = new Hub(() => 0);
        var input = new SuppliedStream([]);
        var output = new MemoryStream();
        using var driver = new StreamConnection(
            hub,
            StreamDriver.CreateFromStdio(input, output, BothRoles)
        );
        var events = new List<string>();
        var user = new UserChannel(driver.Transport, new ProgressRecorder(events));
        user.OnClose += reason => events.Add(reason.ToString());
        driver.Transport.OnShutdown += () => events.Add("shutdown");
        var peer = new QueuingDriver();
        var peerOwner = Transport.Prepare(hub, peer);
        var transport = peerOwner.Transport;
        var calculator = new Provider.CalculatorChannel(transport, new Provider.CalculatorRouter());
        peerOwner.Start();
        driver.Start();
        hub.RunReadyWork();

        SettleWrites();
        var open = output.ToArray();
        new RecordStream(LengthEnvelope.Instance).Process(open, open.Length, peer.Receiver.Receive);
        hub.RunReadyWork();
        input.Append([.. peer.SentBatches.SelectMany(Enclose)]);
        RunUntil(hub, () => user.Connection != null);
        SettleWrites();
        peer.SentBatches.Clear();

        calculator.SendPrompt(FixtureSetup.CreateProgress(default));
        calculator.Close();
        hub.RunReadyWork();
        Assert.Equal(2, peer.SentBatches.Count);
        byte[] remainder = truncated ? LengthEnvelope.Instance.CreateHeader(4) : [];
        input.Append([.. peer.SentBatches.SelectMany(Enclose), .. remainder]);
        input.End();
        // The driver posts both records and signals EOF or disconnection before disposing the stream.
        Assert.True(SpinWait.SpinUntil(() => input.IsDisposed, WaitLimit));

        // The capacity returns once the completion has run, so none remains among the counted tasks.
        void SettleWrites() =>
            RunUntil(hub, () => ((IRecordCapacity)driver.Driver).RecordCapacity.Available > 0);
        bool Pump() => hub.RunReadyWork(1, TimeSpan.FromSeconds(1));
        Assert.True(Pump());
        Assert.True(Pump());
        Assert.Empty(events);
        var error = Assert.Throws<ChannelException>(() => user.Send(new Log("late")));
        Assert.Equal(ErrorCode.ClosedChannel, error.Code);
        Assert.Null(user.CloseReason);
        if (abort)
            driver.Abort();

        var deliveredSeparately = false;
        for (var turn = 0; turn < 16 && Pump(); turn++)
            deliveredSeparately |= events.Count == 1;

        if (abort || truncated)
            Assert.Equal(["ConnectionLoss", "shutdown"], events);
        else
        {
            Assert.Equal(["Active", "ClosedChannel", "shutdown"], events);
            Assert.True(deliveredSeparately);
        }
        Assert.Equal(ErrorCode.ConnectionLoss, driver.Transport.EndReason);
    }
}
