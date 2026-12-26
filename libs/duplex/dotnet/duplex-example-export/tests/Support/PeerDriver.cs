namespace Typeport.Duplex.Example.Export.Tests.Support;

/// <summary>Delivers batches to a transport on the same hub, or drops them without one.</summary>
internal sealed class PeerDriver(Hub hub) : IDriver
{
    public string Name => "memory";

    public DriverRoles Roles => DriverRoles.Client | DriverRoles.Provider;

    public Capabilities Capabilities => Capabilities.Persistent;

    public WriteCompletion WriteCompletion => WriteCompletion.Untracked;

    public IDriverReceiver Receiver { get; private set; } = null!;

    public IDriverReceiver? Peer { get; set; }

    public Transport CreateTransport(TransportOptions? options = null)
    {
        var owner = Transport.Prepare(hub, this, options);
        owner.Start();
        return owner.Transport;
    }

    public void Start(IDriverReceiver receiver) => Receiver = receiver;

    public Submission Submit(byte[] batch, ulong sequence)
    {
        if (Peer is { } peer)
            hub.Post(() => peer.Receive(batch));
        return Submission.Untracked;
    }

    public byte[] GetRandomBytes() => new byte[16];

    public void Dispose() => Peer = null;
}
