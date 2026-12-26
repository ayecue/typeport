using Typeport.Duplex.TestSupport.Tracking.Client;

namespace Typeport.Duplex.TestSupport;

internal sealed class ObserverRecorder(List<string> received) : ObserverRouter
{
    public override void HandleNotice(Notice message) => received.Add($"notice:{message.Text}");

    public override void HandleStatus(Status message) =>
        received.Add($"status:{message.EntityId}:{message.Text}");
}
