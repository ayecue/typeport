namespace Typeport.Duplex.IO.Stream.Tests.Support;

/// <summary>A prepared driver of both roles.</summary>
internal sealed class StreamConnection(
    Hub hub,
    StreamDriver driver,
    ITransportSecurity? security = null,
    TransportOptions? options = null
) : IDisposable
{
    private readonly PreparedTransport owner = driver.Prepare(hub, options, security);

    public StreamConnection(
        Hub hub,
        System.IO.Stream stream,
        ITransportSecurity? security = null,
        TransportOptions? options = null
    )
        : this(hub, StreamDriver.CreateFromStream(stream, StreamSetup.BothRoles), security, options)
    { }

    public StreamDriver Driver => driver;

    public Transport Transport => owner.Transport;

    public long QueuedBytes => driver.QueuedBytes;

    public void Start() => owner.Start();

    public void Abort() => driver.Abort();

    public void Dispose() => driver.Dispose();
}
