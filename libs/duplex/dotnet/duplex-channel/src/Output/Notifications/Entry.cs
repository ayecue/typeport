#nullable enable
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class QueuedMessage
{
    public QueuedMessage(
        MessageType type,
        SendDescription description,
        byte[] body,
        Outbound? call,
        bool needsNegotiation
    )
    {
        Type = type;
        Description = description;
        Body = body;
        Call = call;
        NeedsNegotiation = needsNegotiation;
    }

    public MessageType Type { get; }
    public SendDescription Description { get; }
    public byte[] Body { get; private set; }
    public Outbound? Call { get; }
    public bool NeedsNegotiation { get; private set; }

    public void ReplaceBody(byte[] converted)
    {
        Body = converted;
        NeedsNegotiation = false;
    }
}
