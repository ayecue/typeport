namespace Typeport.Duplex.TestSupport;

internal abstract class TestDriver : IDriver
{
    public virtual string Name => "memory";

    public DriverRoles Roles { get; set; } = DriverRoles.Client | DriverRoles.Provider;

    public Capabilities Capabilities { get; set; } = Capabilities.Persistent;

    public virtual WriteCompletion WriteCompletion => WriteCompletion.Untracked;

    public IDriverReceiver Receiver { get; private set; } = null!;

    public Transport CreateTransport(Hub hub, TransportOptions? options = null)
    {
        var owner = Transport.Prepare(hub, this, options);
        owner.Start();
        return owner.Transport;
    }

    public virtual void Start(IDriverReceiver receiver) => Receiver = receiver;

    public virtual Submission Submit(byte[] record, ulong sequence) => Submission.Untracked;

    public virtual byte[] GetRandomBytes() => new byte[16];

    public virtual void Dispose() { }
}
