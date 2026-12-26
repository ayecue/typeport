#nullable enable
using Typeport.Duplex.Internal.Provider.Batches;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Provider.Strategy.Batch;

/// <summary>Ordered and prompt sends of a provider, which leaves the declared limits to the client.</summary>
public sealed class ProviderBatchPolicy : ISendPolicy<MessageType>
{
    private readonly ProviderPending pending;

    public ProviderBatchPolicy(ProtocolDefinition protocol)
    {
        Catalog = new ProviderCatalog(protocol);
        pending = new ProviderPending(protocol.Version);
    }

    public ProviderCatalog Catalog { get; }

    public SendDescription DescribeNotification(MessageType type, bool isPrompt)
    {
        Catalog.ValidateNotification(type);
        return new SendDescription(type.Id, isPrompt, long.MaxValue);
    }

    public SendDescription DescribeRequest(MessageType type)
    {
        Catalog.ValidateRequest(type);
        return new SendDescription(type.Id, false, long.MaxValue);
    }

    public PendingEncoding SelectPending(MessageType type, SendSession session) =>
        Catalog.Declares(type) ? pending.Select(type, session) : PendingEncoding.Unavailable;

    public bool SupportsSnapshot(MessageType type, SendSession session) =>
        Catalog.SupportsSnapshot(type, session);
}
