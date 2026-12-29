using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Tests.Exchange;

using Client = Typeport.Duplex.TestSupport.Calculator.Client;
using Provider = Typeport.Duplex.TestSupport.Calculator.Provider;

internal sealed class Peers
{
    private sealed class User : Client.UserRouter
    {
        public override ValueTask<bool> HandleConfirm(
            Client.Confirm message,
            IRequestContext<bool> context
        ) => new(message.Question == "continue?");
    }

    public Peers(
        Hub hub,
        Provider.CalculatorRouter router,
        ChannelOptions? options = null,
        TransportOptions? monitoring = null,
        IChannelObserverFactory? observer = null
    )
    {
        Hub = hub;
        Caller = new Peer(hub, monitoring);
        Receiver = new Peer(hub, monitoring);
        Caller.Remote = Receiver;
        Receiver.Remote = Caller;
        options ??= new ChannelOptions { WithoutHealthCheck = true };
        options.Observer = observer;
        Calculator = new Provider.CalculatorChannel(Receiver.Transport, router, options);
        UserChannel = new Client.UserChannel(Caller.Transport, new User(), options);
    }

    public Hub Hub { get; }
    public Peer Caller { get; }
    public Peer Receiver { get; }
    public Client.UserChannel UserChannel { get; }
    public Provider.CalculatorChannel Calculator { get; }

    public void Connect()
    {
        Hub.RunReadyWork();
        Assert.NotNull(UserChannel.Connection);
        Assert.Equal(UserChannel.Connection, Calculator.Connection);
        Caller.Frames.Clear();
        Receiver.Frames.Clear();
    }

    public void PumpUntil(Func<bool> done) =>
        Assert.True(
            SpinWait.SpinUntil(
                () =>
                {
                    Hub.RunReadyWork();
                    return done();
                },
                TimeSpan.FromSeconds(5)
            )
        );
}
