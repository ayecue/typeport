#nullable enable
using System;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Threading;
using Typeport.Duplex.Internal.IO.Stream;

namespace Typeport.Duplex.IO.Stream;

/// <summary>
/// Carries length-delimited records over byte streams, which it owns and closes. Both roles can share one connection by
/// combining their <see cref="DriverRoles"/>. Stopping the hub disposes the driver.
/// </summary>
public sealed class StreamDriver
    : IQueuedBytes,
        IReadControl,
        IWriteNotifications,
        IRecordCapacity,
        IFailureReports
{
    private const int CloseLimitMilliseconds = 5000;

    private readonly StreamPair streams;
    private readonly BatchReader reader;
    private readonly BatchWriter writer;
    private readonly DisconnectReport disconnect = new();
    private readonly object syncRoot = new();
    private CancellationTokenRegistration stopRegistration;
    private Hub? stopHub;
    private IDriverReceiver? receiver;
    private Timer? closeTimer;
    private bool isStreamClosed;
    private int isDisposed;

    private StreamDriver(StreamPair streams, string name, DriverRoles roles)
    {
        this.streams = streams;
        Name = name;
        Roles = roles;
        reader = new BatchReader(streams.Input, streams.Socket, EndInput);
        writer = new BatchWriter(
            streams.Output,
            streams.Socket,
            $"duplex {name} writer",
            cause => End(cause)
        );
    }

    public string Name { get; }

    public DriverRoles Roles { get; }

    public Capabilities Capabilities => Capabilities.Persistent;

    public WriteCompletion WriteCompletion => WriteCompletion.Tracked;

    public long QueuedBytes => writer.QueuedBytes;

    RecordCapacity IRecordCapacity.RecordCapacity =>
        new(writer.HasWriteCapacity() ? BatchWriter.MaxRecordBytes : 0, BatchWriter.MaxRecordBytes);

    /// <param name="stream">Must support a read and a write at the same time.</param>
    public static StreamDriver CreateFromStream(System.IO.Stream stream, DriverRoles roles) =>
        CreateFromStream(stream, roles, "stream");

    /// <summary>Uses the protocol flavour of the underlying connection, e.g. "tcp" for TLS over TCP.</summary>
    public static StreamDriver CreateFromStream(
        System.IO.Stream stream,
        DriverRoles roles,
        string flavour
    )
    {
        VerifyRoles(roles);
        if (string.IsNullOrWhiteSpace(flavour))
            throw new ArgumentException("A stream flavour is required.", nameof(flavour));
        return new StreamDriver(new StreamPair(stream, stream), flavour, roles);
    }

    /// <summary>
    /// Takes the standard streams of this process or the pipes of a child, whose lifetime stays with the caller. The
    /// output must carry nothing except records. The end of the input doesn't interrupt a record being written.
    /// </summary>
    public static StreamDriver CreateFromStdio(
        System.IO.Stream input,
        System.IO.Stream output,
        DriverRoles roles
    )
    {
        VerifyRoles(roles);
        if (ReferenceEquals(input, output))
            throw new ArgumentException(
                "Standard I/O requires separate input and output streams.",
                nameof(output)
            );
        return new StreamDriver(new StreamPair(input, output), "stdio", roles);
    }

    /// <summary>Closes the client if it throws because of its connection.</summary>
    public static StreamDriver CreateFromTcpClient(TcpClient client, DriverRoles roles)
    {
        VerifyRoles(roles);
        try
        {
            client.NoDelay = true;
            var stream = client.GetStream();
            client.Client.Blocking = false;
            return new StreamDriver(new StreamPair(stream, stream, client.Client), "tcp", roles);
        }
        catch
        {
            client.Dispose();
            throw;
        }
    }

    /// <summary>
    /// Creates the transport on the hub's owner. Attach its channels before calling <see cref="PreparedTransport.Start"/>.
    /// Disposes the driver if it throws.
    /// </summary>
    public PreparedTransport Prepare(
        Hub hub,
        TransportOptions? options = null,
        ITransportSecurity? security = null
    )
    {
        try
        {
            var owner = Transport.Prepare(hub, this, options, security);
            RegisterStop(hub);
            return owner;
        }
        catch
        {
            Dispose();
            throw;
        }
    }

    public void Start(IDriverReceiver receiver)
    {
        lock (syncRoot)
        {
            if (this.receiver != null)
                throw new InvalidOperationException("The stream driver has already started.");
            this.receiver = receiver;
        }
        writer.Attach(receiver);
        disconnect.Attach(receiver);
        RegisterStop(receiver.Hub);
        reader.Start(receiver, $"duplex {Name} reader");
    }

    /// <summary>Never blocks on a peer that stops reading.</summary>
    public Submission Submit(byte[] record, ulong sequence) => writer.Submit(record, sequence);

    public byte[] GetRandomBytes()
    {
        var bytes = new byte[16];
        using (var generator = RandomNumberGenerator.Create())
        {
            generator.GetBytes(bytes);
        }
        return bytes;
    }

    // Explicit, because a pause of the application would conflict with one of the transport.
    void IReadControl.PauseReading() => reader.SetPause(true);

    void IReadControl.ResumeReading() => reader.SetPause(false);

    bool IWriteNotifications.TryRequestNotification() => writer.TryRequestNotification();

    /// <summary>
    /// Closes the streams without finishing the record being written, from any thread and even after
    /// <see cref="Dispose"/>. On the hub's owner a started transport has ended when this returns. Elsewhere its
    /// disconnect is posted. Only sockets promise to interrupt a blocked read or write.
    /// </summary>
    public void Abort()
    {
        reader.Abort();
        disconnect.PostLocal();
        CloseImmediately();
        disconnect.HandleOnOwner();
    }

    /// <summary>Closes the streams after the submitted record is written, or after 5 seconds.</summary>
    public void Dispose()
    {
        var first = Interlocked.Exchange(ref isDisposed, 1) == 0;
        reader.Close();
        disconnect.PostLocal();
        if (first)
            CloseAfterWrite();
    }

    private static void VerifyRoles(DriverRoles roles)
    {
        if (
            roles == DriverRoles.None
            || (roles & ~(DriverRoles.Client | DriverRoles.Provider)) != 0
        )
            throw new ArgumentOutOfRangeException(nameof(roles));
    }

    /// <summary>A driver that was prepared and never started must still close its streams with the hub.</summary>
    private void RegisterStop(Hub hub)
    {
        lock (syncRoot)
        {
            if (stopHub != null)
                return;
            stopHub = hub;
        }
        // Runs the callback immediately if the hub is already stopping.
        var registration = hub.StopToken.Register(Dispose);
        lock (syncRoot)
        {
            if (!isStreamClosed)
            {
                stopRegistration = registration;
                return;
            }
        }
        registration.Dispose();
    }

    private void EndInput(FailureCategory? cause, bool isEndOfStream)
    {
        // Closing the input gate wakes the reader. During disposal only the writer,
        // the five-second timer or an explicit Abort may close the output.
        if (Volatile.Read(ref isDisposed) != 0)
            return;
        if (isEndOfStream && streams.HasSeparateOutput)
        {
            disconnect.PostEndOfStream();
            CloseAfterWrite();
        }
        else
            End(cause, isEndOfStream);
    }

    private void End(FailureCategory? cause, bool isEndOfStream = false)
    {
        // Closing either side ends the other's thread, which would report an end without this cause.
        if (isEndOfStream)
            disconnect.PostEndOfStream();
        else
            disconnect.Post(cause);
        CloseImmediately();
    }

    private void CloseAfterWrite()
    {
        if (!writer.Close())
        {
            CloseImmediately();
            return;
        }
        lock (syncRoot)
        {
            if (!isStreamClosed)
                closeTimer ??= new Timer(
                    _ => CloseImmediately(),
                    null,
                    CloseLimitMilliseconds,
                    Timeout.Infinite
                );
        }
    }

    private void CloseImmediately()
    {
        reader.Close();
        writer.Abort();
        CancellationTokenRegistration registration;
        lock (syncRoot)
        {
            if (isStreamClosed)
                return;
            isStreamClosed = true;
            closeTimer?.Dispose();
            closeTimer = null;
            registration = stopRegistration;
        }
        registration.Dispose();
        streams.Close();
    }
}
