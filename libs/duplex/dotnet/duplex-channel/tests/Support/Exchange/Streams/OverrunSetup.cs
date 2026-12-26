using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests.Exchange;

public abstract class OverrunSetup
{
    private protected const string Rejection = "Failure(id 0, Overload, )";
    private protected const string Credit = "MessageCredit(id 0, count 1)";

    private protected sealed class SumRouter : CalculatorRouter
    {
        public List<IStreamReader<long, Unit>> Readers { get; } = [];
        public List<CancellationToken> Cancellations { get; } = [];
        public TaskCompletionSource<long> Response { get; } = new();

        public override ValueTask<long> HandleSum(
            Sum message,
            IRequestContext<long> context,
            IStreamReader<long, Unit> reader
        )
        {
            Readers.Add(reader);
            Cancellations.Add(context.Cancellation);
            return new(Response.Task);
        }
    }

    private protected readonly Hub hub = new(() => 0);
    private protected readonly SumRouter router = new();
    private protected readonly CallbackCodec codec = new();
    private protected readonly Peers peers;

    private protected OverrunSetup()
    {
        peers = new Peers(
            hub,
            router,
            new ChannelOptions
            {
                Codec = codec,
                StreamWindow = 2,
                WithoutHealthCheck = true,
            }
        );
        peers.Connect();
        peers.Receiver.Remote = null;
    }

    private protected Transport Transport => peers.Receiver.Transport;
    private protected List<string> Frames => peers.Receiver.Frames;

    private protected IStreamReader<long, Unit> StartSum()
    {
        Send(WriteSum);
        Assert.Equal([Credit], Frames);
        Frames.Clear();
        return Assert.Single(router.Readers);
    }

    private protected void Send(Action<FrameEncoder> write)
    {
        Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                peers.Calculator.Connection!.Value,
                (_, frames) => write(frames)
            )
        );
        hub.RunReadyWork();
    }

    private protected static void WriteSum(FrameEncoder frames) =>
        frames.WriteMessage(Sum.MessageType.Id, 0, writer => SumCodec.Write(writer, new Sum()));

    private protected void WriteItems(FrameEncoder frames, params long[] items)
    {
        foreach (var item in items)
            frames.WriteSegment(
                FrameKind.MessageItem,
                0,
                body => codec.EncodePayload(SumCodec.MessageItemOperations, item, body)
            );
    }
}
