#nullable enable
using System;
using System.Collections.Generic;
using System.Net.Http;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Client.Driver.Http;

public sealed partial class HttpDriver
    : IQueuedBytes,
        IStreamWindow,
        IReadControl,
        IWriteNotifications,
        IRecordCapacity
{
    private readonly ClientHttpOptions options;
    private readonly HttpClient client;
    private readonly bool ownsClient;
    private readonly object sync = new();
    private readonly Queue<byte[]> posts = new();
    private readonly CancellationTokenSource stop = new();
    private CancellationTokenRegistration registration;
    private IDriverReceiver? receiver;
    private TaskCompletionSource<bool>? pauseGate;
    private int queuedBytes;
    private bool notify;
    private bool capacityChanged;
    private Submission? rejection;
    private bool posting;
    private string? id;
    private ulong receivedCursor;
    private ulong ackdCursor;

    /// <summary>A supplied client is borrowed and must disable redirects and retries.</summary>
    public HttpDriver(ClientHttpOptions options, HttpClient? client = null)
    {
        this.options = options ?? throw new ArgumentNullException(nameof(options));
        ownsClient = client == null;
        this.client = client ?? new HttpClient(new HttpClientHandler { AllowAutoRedirect = false });
    }

    public string Name => options.Mode.Name;
    public DriverRoles Roles => DriverRoles.Client;
    public Capabilities Capabilities => Capabilities.Persistent;
    public WriteCompletion WriteCompletion => WriteCompletion.Untracked;
    public uint StreamWindow => HttpMode.StreamWindow;

    public byte[] GetRandomBytes() => Headers.CreateRandomBytes();

    public long QueuedBytes
    {
        get
        {
            lock (sync)
                return queuedBytes;
        }
    }

    public RecordCapacity RecordCapacity
    {
        get
        {
            lock (sync)
                return new RecordCapacity(GetCapacity(queuedBytes), GetCapacity(0));
        }
    }

    private bool IsClosed => rejection.HasValue;

    private int GetCapacity(int queuedBytes) =>
        Records.GetCapacity(Math.Min(options.MaxPostBytes, options.MaxQueuedBytes - queuedBytes));

    public void Start(IDriverReceiver receiver)
    {
        lock (sync)
        {
            if (IsClosed || this.receiver != null)
                throw new InvalidOperationException(
                    "HTTP driver cannot be started twice or after disposal"
                );
            this.receiver = receiver ?? throw new ArgumentNullException(nameof(receiver));
        }
        var registration = receiver.Hub.StopToken.Register(Dispose);
        lock (sync)
        {
            if (!IsClosed)
            {
                this.registration = registration;
                return;
            }
        }
        registration.Dispose();
    }

    public Submission Submit(byte[] record, ulong sequence)
    {
        lock (sync)
        {
            // A submission can reach the driver before the hub processes a posted disconnect.
            if (rejection is Submission submission)
                return submission;
            if (receiver == null)
                return Submission.Fail(ErrorCode.ConnectionLoss);
            if (record.Length > 0 && record.Length <= GetCapacity(queuedBytes))
            {
                var body = Records.Encode(record);
                posts.Enqueue(body);
                queuedBytes += body.Length;
                Start();
                return Submission.Untracked;
            }
            // Submit reports Overload directly. Only later submissions see a closed connection.
            Close(ErrorCode.ConnectionLoss);
        }
        CancelRequests();
        return Submission.Fail(ErrorCode.Overload);
    }

    bool IWriteNotifications.TryRequestNotification()
    {
        lock (sync)
        {
            if (IsClosed || queuedBytes == 0)
                return false;
            notify = !capacityChanged;
            if (capacityChanged)
            {
                capacityChanged = false;
                receiver!.Hub.Post(receiver.ResumeWrites);
            }
            return true;
        }
    }

    void IReadControl.PauseReading()
    {
        lock (sync)
            if (!IsClosed)
                pauseGate ??= new TaskCompletionSource<bool>(
                    TaskCreationOptions.RunContinuationsAsynchronously
                );
    }

    void IReadControl.ResumeReading()
    {
        lock (sync)
        {
            pauseGate?.TrySetResult(true);
            pauseGate = null;
        }
    }

    public void Dispose() => End(ErrorCode.ConnectionLoss);

    private void End(ErrorCode reason, FailureCategory? failure = null, bool eof = false)
    {
        lock (sync)
        {
            if (IsClosed)
                return;
            Close(reason, failure);
        }
        try
        {
            if (eof)
                receiver?.PostEndOfStream();
            else
                receiver?.PostDisconnect(reason, failure);
        }
        finally
        {
            CancelRequests();
        }
    }

    private void Close(ErrorCode reason, FailureCategory? failure = null)
    {
        rejection = Submission.Fail(reason, failure);
        posts.Clear();
        queuedBytes = 0;
        pauseGate?.TrySetCanceled();
    }

    private void CancelRequests()
    {
        registration.Dispose();
        stop.Cancel();
        if (ownsClient)
            client.Dispose();
    }
}
