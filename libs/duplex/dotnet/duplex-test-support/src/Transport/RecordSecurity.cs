namespace Typeport.Duplex.TestSupport;

// Marks sealed records so tests can distinguish them from handshake writes.
internal sealed class RecordSecurity(
    bool initiate = false,
    SecurityLevel level = SecurityLevel.Encryption
) : ITransportSecurity, ISecureSession
{
    public Action? OnLevel { get; set; }

    public Action? OnCreate { get; set; }

    public Action? OnHandshake { get; set; }

    public SecurityLevel Level
    {
        get
        {
            var callback = OnLevel;
            OnLevel = null;
            callback?.Invoke();
            return level;
        }
    }

    public bool SignsBatches => false;
    public bool IsReady { get; set; } = !initiate;
    public bool IsRejecting { get; set; }
    public int SealCount { get; private set; }

    public ISecureSession CreateSession(byte core)
    {
        OnCreate?.Invoke();
        return this;
    }

    public byte[]? StartHandshake()
    {
        OnHandshake?.Invoke();
        return initiate ? [1] : null;
    }

    public byte[] Seal(byte[] batch)
    {
        SealCount++;
        return [0xAA, .. batch];
    }

    public bool TryReceive(byte[] bytes, out byte[]? batch, out byte[]? reply)
    {
        batch = IsReady ? bytes : null;
        reply = IsReady ? null : [2];
        IsReady = true;
        return !IsRejecting;
    }
}
