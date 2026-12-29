using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.TestSupport;

internal sealed class TrackerRecorder(List<string> entries) : TrackerRouter
{
    public override void HandleEvent(Event message) => entries.Add($"event:{message.Text}");

    public override void HandlePosition(Position message) =>
        entries.Add($"position:{message.EntityId}:{message.Text}");

    public override ValueTask<uint> HandleEcho(Echo message, IRequestContext<uint> context)
    {
        entries.Add($"echo:{message.Value}");
        return new(message.Value);
    }
}
