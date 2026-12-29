#nullable enable
namespace Typeport.Duplex;

public sealed class HealthCheck
{
    public static readonly HealthCheck Default = new HealthCheck(5000, 2, 3);

    public HealthCheck(uint interval, uint unhealthyThreshold, uint closeThreshold)
    {
        Interval = interval;
        UnhealthyThreshold = unhealthyThreshold;
        CloseThreshold = closeThreshold;
    }

    public uint Interval { get; }

    public uint UnhealthyThreshold { get; }

    public uint CloseThreshold { get; }

    public HealthCheck ApplyOverrides(
        uint? interval,
        uint? unhealthyThreshold,
        uint? closeThreshold
    ) =>
        new HealthCheck(
            interval ?? Interval,
            unhealthyThreshold ?? UnhealthyThreshold,
            closeThreshold ?? CloseThreshold
        );
}
