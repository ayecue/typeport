#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>Reads the gauges of an object without retaining it. The object must be fully constructed.</summary>
public sealed class GaugeAccess<TGauges>
    where TGauges : struct
{
    public GaugeAccess(IGaugeSource<TGauges> source, Hub hub) =>
        Owner = new OwnerAccess(source, hub);

    public OwnerAccess Owner { get; }

    /// <summary>Requires the hub's owner. Returns null once the object was collected.</summary>
    /// <param name="isDetailed">Allows a scan of every active request.</param>
    public TGauges? Read(bool isDetailed)
    {
        Owner.Verify();
        return (Owner.Target as IGaugeSource<TGauges>)?.ReadGauges(isDetailed);
    }
}
