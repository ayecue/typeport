namespace Typeport.Duplex.TestSupport;

internal sealed class ControlledDriver
    : TestDriver,
        IQueuingDriver,
        IReadControl,
        IWriteNotifications
{
    public override string Name => "controlled";

    public List<string> Events { get; } = [];

    public List<byte[]> SentBatches { get; } = [];

    public long QueuedBytes { get; set; }

    public bool CanNotify { get; set; } = true;

    public int NotificationRequests { get; private set; }

    public Action? OnPause { get; set; }

    public Action? OnResume { get; set; }

    public Action? OnRequest { get; set; }

    public override Submission Submit(byte[] batch, ulong sequence)
    {
        SentBatches.Add(batch);
        return Submission.Untracked;
    }

    public void PauseReading()
    {
        Events.Add("pause");
        OnPause?.Invoke();
    }

    public void ResumeReading()
    {
        Events.Add("resume");
        OnResume?.Invoke();
    }

    public bool TryRequestNotification()
    {
        NotificationRequests++;
        OnRequest?.Invoke();
        return CanNotify;
    }
}
