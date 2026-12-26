#nullable enable
using System;
using Typeport.Duplex.Client.Strategy;
using Typeport.Duplex.Client.Strategy.Batch;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Client;

namespace Typeport.Duplex;

/// <summary>Opens one connection. Reconnecting takes a new channel.</summary>
public abstract class ClientChannel : DuplexChannel, IClientSender
{
    private readonly ClientConnector connector;
    private readonly ClientCatalog catalog;

    protected ClientChannel(
        Transport transport,
        ProtocolBinding binding,
        Router router,
        ClientOptions? options,
        object? open
    )
        : this(
            transport,
            binding,
            router,
            options,
            new ClientConnector(binding.Definition, open),
            new ClientBatchPolicy(
                binding.Definition,
                new ClientBatchOptions(options?.Channel.SkipValidation != true)
            )
        ) { }

    private ClientChannel(
        Transport transport,
        ProtocolBinding binding,
        Router router,
        ClientOptions? options,
        ClientConnector connector,
        ClientBatchPolicy policy
    )
        : base(
            EndpointRegistration.Register(
                transport,
                binding,
                Role.Client,
                router,
                options?.Channel,
                connector,
                policy
            )
        )
    {
        this.connector = connector;
        catalog = policy.Catalog;
    }

    /// <inheritdoc/>
    /// <exception cref="ChannelException">The channel has no active connection (<see cref="ChannelExceptionKind.Unavailable"/>).</exception>
    public ClientSession GetSession() => new ClientSession(catalog, CreateDeliverySender());

    public sealed override event Action<ActiveConnection>? OnAck
    {
        add => connector.OnAck += value;
        remove => connector.OnAck -= value;
    }

    public VersionRefusal? VersionRefusal => connector.VersionRefusal;
    protected object? AckPayload => connector.AckPayload;
    protected object? DenialPayload => connector.DenialPayload;
}
