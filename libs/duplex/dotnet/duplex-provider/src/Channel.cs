#nullable enable
using System;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Provider;
using Typeport.Duplex.Provider.Strategy;
using Typeport.Duplex.Provider.Strategy.Batch;

namespace Typeport.Duplex;

public abstract class ProviderChannel : DuplexChannel, IProviderSender
{
    private readonly ProviderListener listener;
    private readonly ProviderCatalog catalog;

    protected ProviderChannel(
        Transport transport,
        ProtocolBinding binding,
        Router router,
        ProviderOptions? options,
        IConnectionHandler? handler = null
    )
        : this(
            transport,
            binding,
            router,
            options,
            new ProviderListener(binding.Definition, handler, options?.Migrations),
            new ProviderBatchPolicy(binding.Definition)
        ) { }

    private ProviderChannel(
        Transport transport,
        ProtocolBinding binding,
        Router router,
        ProviderOptions? options,
        ProviderListener listener,
        ProviderBatchPolicy policy
    )
        : base(
            EndpointRegistration.Register(
                transport,
                binding,
                Role.Provider,
                router,
                options?.Channel,
                listener,
                policy
            )
        )
    {
        this.listener = listener;
        catalog = policy.Catalog;
    }

    /// <inheritdoc/>
    /// <exception cref="ChannelException">The channel has no active connection (<see cref="ChannelExceptionKind.Unavailable"/>).</exception>
    public ProviderSession GetSession() => new ProviderSession(catalog, CreateDeliverySender());

    public sealed override event Action<ActiveConnection>? OnAck
    {
        add => listener.OnAck += value;
        remove => listener.OnAck -= value;
    }
}
