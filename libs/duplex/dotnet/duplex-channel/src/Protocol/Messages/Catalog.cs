#nullable enable
namespace Typeport.Duplex.Internal.Protocol;

// Each peer numbers the messages it receives, so an ID without its receiver is ambiguous.
internal sealed class MessageCatalog
{
    private readonly ProtocolDefinition protocol;
    private readonly Role localRole;

    public MessageCatalog(ProtocolDefinition protocol, Role localRole)
    {
        this.protocol = protocol;
        this.localRole = localRole;
    }

    public MessageType? FindInbound(uint id)
    {
        var types = protocol.Messages[(int)localRole];
        return id < types.Count ? types[(int)id] : null;
    }
}
