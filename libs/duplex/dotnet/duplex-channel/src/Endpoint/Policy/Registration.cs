#nullable enable
using System;
using Typeport.Duplex.Internal.Channel;
using Typeport.Duplex.Internal.Protocol;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Integration;

public static class EndpointRegistration
{
    public static VersionNumber CoreVersion => SupportedCore.Version;

    public static EndpointHandle Register(
        Transport transport,
        ProtocolBinding binding,
        Role role,
        Router router,
        ChannelOptions? options,
        IEndpointHandler events,
        ISendPolicy<MessageType> sends
    )
    {
        transport.Hub.VerifyOwner();
        if (role != Role.Client && role != Role.Provider)
            throw new ArgumentOutOfRangeException(nameof(role));
        if (router == null)
            throw new ArgumentNullException(nameof(router));
        if (events == null)
            throw new ArgumentNullException(nameof(events));
        if (binding == null)
            throw new ArgumentNullException(nameof(binding));
        if (sends == null)
            throw new ArgumentNullException(nameof(sends));
        var setup = new ChannelSetup(transport, binding, role, router, options, sends);
        var policy = new EndpointPolicy(transport, binding.Definition, role, setup, events);
        var handle = new EndpointHandle(transport.Hub, setup, sends);
        // The driver can already be disposed. Attachment still posts the channel's close for subscribers.
        if (transport.EndReason == null)
            policy.Prepare();
        setup.Endpoint.Attach(policy);
        return handle;
    }
}

/// <summary>Prepares the handshake request before the route is visible to the peer.</summary>
public sealed class EndpointPreparation
{
    private readonly EndpointPolicy policy;
    private bool prepared;
    internal bool IsComplete { get; set; }

    internal EndpointPreparation(EndpointPolicy policy) => this.policy = policy;

    public HealthCheck? HealthCheck => policy.Settings.HealthCheck;

    public byte[] GetRandomBytes()
    {
        VerifyClient();
        return policy.Output.Route.GetRandomBytes();
    }

    public HandshakeMessage CreateOpen(
        uint id,
        VersionNumber core,
        VersionNumber protocol,
        uint fingerprint,
        object? value
    )
    {
        VerifyClient();
        if (prepared)
            throw new InvalidOperationException("The Open was already prepared");
        prepared = true;
        if (!policy.Supports(core, protocol, fingerprint))
            throw new ArgumentException("Unsupported handshake version");
        var payload = policy.Payloads.Encode(policy.Protocol.Handshake?.Open, value);
        return new HandshakeMessage(
            policy,
            new Control(FrameKind.Open)
            {
                Id = id,
                Core = core,
                Protocol = protocol,
                Fingerprint = fingerprint,
                Payload = payload,
            }
        );
    }

    private void VerifyClient()
    {
        policy.VerifyOwner();
        if (IsComplete || policy.Role != Role.Client)
            throw new InvalidOperationException("No client request is being prepared");
    }
}
