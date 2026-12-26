#nullable enable
using Typeport.Duplex.Internal.Client.Batches;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Client.Strategy.Batch;

/// <summary>Ordered and prompt sends of a client.</summary>
public sealed class ClientBatchPolicy : ISendPolicy<MessageType>
{
    private readonly ClientPending pending;
    private readonly bool validates;

    public ClientBatchPolicy(ProtocolDefinition protocol, ClientBatchOptions options)
    {
        Catalog = new ClientCatalog(protocol);
        pending = new ClientPending(protocol.Version);
        validates = options.Validates;
    }

    public ClientCatalog Catalog { get; }

    public SendDescription DescribeNotification(MessageType type, bool isPrompt)
    {
        Catalog.ValidateNotification(type);
        return new SendDescription(type.Id, isPrompt, GetBodyLimit(type));
    }

    public SendDescription DescribeRequest(MessageType type)
    {
        Catalog.ValidateRequest(type);
        return new SendDescription(type.Id, false, GetBodyLimit(type));
    }

    public PendingEncoding SelectPending(MessageType type, SendSession session) =>
        Catalog.Declares(type) ? pending.Select(type, session) : PendingEncoding.Unavailable;

    public bool SupportsSnapshot(MessageType type, SendSession session) =>
        Catalog.SupportsSnapshot(type, session);

    private long GetBodyLimit(MessageType type) => validates ? type.Limit : long.MaxValue;
}
