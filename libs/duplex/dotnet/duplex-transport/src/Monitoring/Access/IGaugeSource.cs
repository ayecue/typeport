#nullable enable
namespace Typeport.Duplex.Integration;

public interface IGaugeSource<TGauges>
    where TGauges : struct
{
    /// <summary>Copies existing state. Never calls a driver, strategy or codec.</summary>
    /// <param name="isDetailed">Allows a scan of every active request.</param>
    TGauges ReadGauges(bool isDetailed);
}
