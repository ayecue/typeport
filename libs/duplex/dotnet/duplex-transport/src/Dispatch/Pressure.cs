#nullable enable
namespace Typeport.Duplex.Internal.Network;

/// <summary>Considers only ready messages. Those behind an incomplete fragment need more input to become ready.</summary>
internal sealed class ReadPressure
{
    private const int PauseAbove = 4096;
    private const int ResumeBelow = 1024;
    private const int PauseAboveBytes = 1024 * 1024;
    internal const int ResumeBelowBytes = 256 * 1024;

    private readonly IReadControl? reads;
    private readonly TransportPublisher? metrics;
    private bool hasExcessBytes;

    public ReadPressure(IDriver driver, TransportPublisher? metrics = null)
    {
        reads = driver as IReadControl;
        this.metrics = metrics;
    }

    /// <summary>
    /// Depends on the message count alone, because it permits rejecting requests. Also set for a driver that cannot
    /// pause.
    /// </summary>
    public bool HasExcessMessages { get; private set; }

    public bool IsPaused { get; private set; }

    public void HandleEnqueue(int readyCount)
    {
        if (HasExcessMessages || readyCount <= PauseAbove)
            return;
        HasExcessMessages = true;
        UpdateDriver();
    }

    public void HandleDispatch(int readyCount)
    {
        if (!HasExcessMessages || readyCount >= ResumeBelow)
            return;
        HasExcessMessages = false;
        UpdateDriver();
    }

    /// <summary>
    /// Takes the records of the ready messages, or 0 while those wait for write capacity: the peer may not read again
    /// before its own output is read.
    /// </summary>
    public void HandleBytes(long recordBytes)
    {
        if (recordBytes > PauseAboveBytes)
            hasExcessBytes = true;
        else if (recordBytes < ResumeBelowBytes)
            hasExcessBytes = false;
        UpdateDriver();
    }

    private void UpdateDriver()
    {
        var pause = HasExcessMessages || hasExcessBytes;
        if (pause == IsPaused)
            return;
        IsPaused = pause;
        if (pause)
        {
            metrics?.RecordReadPause();
            reads?.PauseReading();
        }
        else
            reads?.ResumeReading();
    }
}
