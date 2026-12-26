#nullable enable
namespace Typeport.Duplex;

/// <summary>
/// Lets a transport suspend input while its handlers are behind. The transport calls it from the hub, and only when the
/// state changes. Batches the driver has already posted may still arrive.
/// </summary>
public interface IReadControl
{
    void PauseReading();

    void ResumeReading();
}
