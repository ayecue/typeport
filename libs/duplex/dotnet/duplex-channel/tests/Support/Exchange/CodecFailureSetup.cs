using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

using Provider = Typeport.Duplex.TestSupport.Calculator.Provider;

internal sealed class CodecFailureSetup
{
    internal readonly InvalidOperationException error = new("close callback");
    internal readonly CallbackCodec codec = new();
    internal readonly Handlers handlers = new();
    internal readonly Hub hub = new(() => 0);
    internal readonly Peers peers;

    internal CodecFailureSetup()
    {
        peers = CreatePeers();
    }

    internal Peers CreatePeers()
    {
        var created = new Peers(
            hub,
            handlers,
            new ChannelOptions { Codec = codec, WithoutHealthCheck = true }
        );
        created.Connect();
        return created;
    }

    internal void CloseOnDecode(string payload, DuplexChannel channel)
    {
        channel.OnClose += _ => throw error;
        codec.OnDecode = name =>
        {
            if (name != payload)
                return;
            codec.OnDecode = null;
            channel.Close();
        };
    }

    internal Task Start(string payload)
    {
        switch (payload.Split('.')[0])
        {
            case "Sum":
                var sum = peers.UserChannel.Sum(new Sum(), Token);
                Assert.True(sum.Writer.WriteAsync(10).IsCompletedSuccessfully);
                return sum.Result;
            case "Count":
                // Without its end, the stream still needs a Cancel.
                handlers.OnCount = async writer =>
                {
                    await writer.StartAsync(Provider.Phase.Active);
                    await writer.WriteAsync(1);
                    return await new TaskCompletionSource<ulong>().Task;
                };
                return peers.UserChannel.Count(new Count(1), Token).Result;
            case "Divide":
                return peers.UserChannel.DivideAsync(new Divide(1, 0), Token);
            default:
                return peers.UserChannel.AddAsync(new Add(1, 2), Token);
        }
    }
}
