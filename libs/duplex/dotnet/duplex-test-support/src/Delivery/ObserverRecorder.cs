using Typeport.Duplex.TestSupport.Tracking.Client;

namespace Typeport.Duplex.TestSupport;

internal sealed class ObserverRecorder(List<string> entries) : ObserverRouter
{
    public override void HandleNotice(Notice message) => entries.Add($"notice:{message.Text}");

    public override void HandleStatus(Status message) =>
        entries.Add($"status:{message.EntityId}:{message.Text}");
}
