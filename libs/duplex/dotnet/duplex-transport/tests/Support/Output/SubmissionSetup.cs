using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Internal.Network;

namespace Typeport.Duplex.Tests;

internal sealed class SubmissionSetup : IDriver, IRecordCapacity, IWriteNotifications
{
    public static readonly SliceRoute Route = new(Role.Client, 7, 42);
    public readonly Hub Hub;
    public readonly BatchSender Sender;
    public readonly TransportWriter Writer;
    public readonly TransportSession Session;
    public readonly SubmissionObserver Observer = new();
    public readonly List<(byte[] Bytes, ulong Sequence)> Records = [];
    public Func<ulong, Submission> OnSubmit = _ => Submission.Complete;
    public Func<RecordCapacity>? OnCapacity;
    public Action? OnDisconnect;
    public RecordCapacity Capacity = new(int.MaxValue, int.MaxValue);
    public bool Notifies = true;
    public int Requests;
    public long Now;
    public FailureCategory? Failure;
    public bool FailedDuringSubmission;

    public SubmissionSetup(
        WriteCompletion completion = WriteCompletion.Tracked,
        ITransportSecurity? security = null
    )
    {
        Hub = new Hub(() => Now);
        WriteCompletion = completion;
        Session = new TransportSession(security);
        var metrics = new TransportPublisher(Hub, Observer);
        Sender = new BatchSender(this, completion, Session, Disconnect, metrics);
        Writer = new ScheduleTarget(Hub, this, Sender, metrics).Writer;
    }

    public void Write(byte value)
    {
        Writer.TryBegin(null, Route, 0, 100)!.WriteEncodedMessage(0, null, [value]);
        Writer.CommitFrame(Writer.FrameNumber);
        Writer.ScheduleFlush();
    }

    public void AssertFailureDuringPeerSubmission(Exception error)
    {
        var peer = new SubmissionSetup();
        peer.Sender.Start();
        peer.OnSubmit = _ =>
        {
            Hub.RunReadyWork();
            return Submission.Complete;
        };
        peer.Write(2);
        Assert.Same(error, Record.Exception(() => peer.Hub.RunReadyWork()));
        Assert.Null(peer.Session.EndReason);
    }

    public SelectionStrategy SubmitDelivery()
    {
        var strategy = new SelectionStrategy();
        var message = new MessageType("Position", 0, 0, Role.Client, 100, null);
        Writer.Register(strategy);
        Writer.Bind<SelectionStrategy, int>(Route, message, 100, () => true);
        Writer.SubmitDelivery(Writer.GetBinding(Route, message), message, 1, [0, 1, 1]);
        return strategy;
    }

    public void Disconnect(ErrorCode reason, FailureCategory? cause)
    {
        Assert.Null(Session.EndReason);
        Session.End(reason);
        Failure = cause;
        FailedDuringSubmission = Sender.IsPending;
        Writer.Clear();
        OnDisconnect?.Invoke();
    }

    public void Resume()
    {
        Sender.ResumeWrites();
        Writer.ResumeWrites();
        Hub.RunReadyWork();
    }

    public string Name => "test";
    public DriverRoles Roles => DriverRoles.Client;
    public Capabilities Capabilities => Capabilities.Persistent;
    public WriteCompletion WriteCompletion { get; }
    public RecordCapacity RecordCapacity
    {
        get
        {
            var callback = OnCapacity;
            OnCapacity = null;
            return callback?.Invoke() ?? Capacity;
        }
    }

    public bool TryRequestNotification()
    {
        Requests++;
        return Notifies;
    }

    public Submission Submit(byte[] record, ulong sequence)
    {
        Records.Add((record, sequence));
        if (record.Length > Capacity.Limit)
            return Submission.Fail(ErrorCode.Overload);
        Assert.True(record.Length <= Capacity.Available);
        return OnSubmit(sequence);
    }

    public byte[] GetRandomBytes() => new byte[16];

    public void Start(IDriverReceiver receiver) { }

    public void Dispose() { }
}
