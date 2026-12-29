#nullable enable

namespace Typeport.Duplex.Integration;

/// <summary>Version advice for a refusal. Only the captured input supplies the correlation ID.</summary>
public sealed class RefusalDetails
{
    private readonly ErrorCode reason;
    private readonly VersionNumber core;
    private readonly VersionNumber protocol;
    private readonly ushort[] majors;

    public RefusalDetails(
        ErrorCode reason,
        VersionNumber core,
        VersionNumber protocol,
        params ushort[] majors
    )
    {
        this.reason = reason;
        this.core = core;
        this.protocol = protocol;
        this.majors = (ushort[])majors.Clone();
    }

    internal Control CreateControl(uint id, byte[] payload) =>
        new Control(FrameKind.Refuse)
        {
            Id = id,
            Reason = reason,
            Core = core,
            Protocol = protocol,
            Majors = majors,
            Payload = payload,
        };
}
