using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.TestSupport;

internal sealed class UserHandlers(ScenarioSettings settings, JsonArray receivedMessages)
    : UserRouter
{
    public override void HandleProgress(Progress message)
    {
        if (!settings.Handles("Progress"))
        {
            return;
        }
        var fields = new JsonObject { ["phase"] = message.Phase.ToString() };
        if (message.Eta is { } eta)
        {
            fields["eta"] = eta;
        }
        receivedMessages.Add(new JsonObject { ["Progress"] = fields });
    }

    public override ValueTask<bool> HandleConfirm(Confirm message, IRequestContext<bool> context) =>
        settings.Handles("Confirm")
            ? new(message.Question.EndsWith('?'))
            : base.HandleConfirm(message, context);
}
