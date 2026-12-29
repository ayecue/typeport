#nullable enable
namespace Typeport.Duplex;

public abstract class Message
{
    public abstract MessageType GetMessageType();
}
