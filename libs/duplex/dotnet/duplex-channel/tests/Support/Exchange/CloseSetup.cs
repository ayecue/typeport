using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests.Exchange;

/// <summary>A calculator whose transport also has a tracker with an incomplete fragmented event.</summary>
internal sealed class CloseSetup
{
    private sealed class EventRecorder(List<string> names) : TrackerRouter
    {
        public override void HandleEvent(Event message) => names.Add(message.Text);
    }

    private readonly byte[] update = FragmentSetup.EncodeFrame(encoder =>
        encoder.WriteMessage(
            Event.MessageType.Id,
            null,
            writer => EventCodec.Write(writer, new Event("event"))
        )
    );

    public CloseSetup()
    {
        Hub = new Hub(() => Now);
        Peers = new Peers(Hub, Handlers);
        _ = new TrackerChannel(
            Transport,
            new EventRecorder(Events),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        Peers.Connect();
        Peers.Receiver.Remote = null;
        FragmentSetup.Open(Transport, Tracking.Definition);
        Hub.RunReadyWork();
        Calculator.OnEnd += reason => Events.Add($"end {reason}");
        Frames.Clear();
    }

    public long Now { get; set; }
    public Hub Hub { get; }
    public Handlers Handlers { get; } = new();
    public Peers Peers { get; }
    public CalculatorChannel Calculator => Peers.Calculator;
    public Transport Transport => Peers.Receiver.Transport;
    public List<string> Events => Handlers.Events;
    public List<string> Frames => Peers.Receiver.Frames;

    public void SendFirstFragment() =>
        Transport.Receive(
            FragmentSetup.EncodeFragment(
                update,
                0,
                FragmentSetup.FirstFragmentLength,
                definition: Tracking.Definition
            )
        );

    public void SendLastFragment()
    {
        Transport.Receive(
            FragmentSetup.EncodeFragment(
                update,
                FragmentSetup.FirstFragmentLength,
                update.Length,
                definition: Tracking.Definition
            )
        );
        Hub.RunReadyWork();
    }

    public void Send(Action<FrameEncoder> write) => Send(Calculator.Connection!.Value, write);

    public void Send(uint connection, Action<FrameEncoder> write) =>
        Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                connection,
                (_, encoder) => write(encoder)
            )
        );

    public void SendAdd(uint id) =>
        Send(encoder =>
            encoder.WriteMessage(
                Add.MessageType.Id,
                id,
                writer => AddCodec.Write(writer, new Add(1, 2))
            )
        );

    public void SendOpen() =>
        Send(0, encoder => encoder.WriteControl(FragmentSetup.CreateOpen(Calculation.Definition)));

    public void SendLogAndClose() =>
        Send(encoder =>
        {
            WriteLog(encoder);
            WriteClose(encoder);
        });

    public static void WriteLog(FrameEncoder encoder) =>
        encoder.WriteMessage(
            Log.MessageType.Id,
            null,
            writer => LogCodec.Write(writer, new Log("log"))
        );

    public static void WriteClose(FrameEncoder encoder) =>
        encoder.WriteControl(new Control(FrameKind.Close) { Reason = ErrorCode.Denial });
}
