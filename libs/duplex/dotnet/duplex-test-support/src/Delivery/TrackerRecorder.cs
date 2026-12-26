using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.TestSupport;

internal sealed class TrackerRecorder(List<string> received) : TrackerRouter
{
    public override void HandleEvent(Event message) => received.Add($"event:{message.Text}");

    public override void HandlePosition(Position message) =>
        received.Add($"position:{message.EntityId}:{message.Text}");

    public override ValueTask<uint> HandleEcho(Echo message, IRequestContext<uint> context)
    {
        received.Add($"echo:{message.Value}");
        return new(message.Value);
    }
}
