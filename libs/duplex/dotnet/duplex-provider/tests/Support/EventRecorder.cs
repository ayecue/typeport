using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests;

internal sealed class EventRecorder(List<string> names) : TrackerRouter
{
    public override void HandleEvent(Event message) => names.Add(message.Text);
}
