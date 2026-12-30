#nullable enable
using System;
using Typeport.Duplex.Internal.Network;

namespace Typeport.Duplex.Integration;

/// <summary>One local role and channel ID on a transport. Detachment is permanent.</summary>
public sealed partial class EndpointRoute
{
    private readonly Transport transport;
    private readonly uint channel;
    private readonly Role role;
    private Internal.Network.EndpointRegistration? registration;
    private bool attached;
    private bool secure;

    public EndpointRoute(
        Transport transport,
        uint channel,
        Role role,
        Capabilities requiredCapabilities
    )
    {
        transport.Hub.VerifyOwner();
        transport.ValidateRegistration();
        transport.Profile.Validate(role, requiredCapabilities);
        this.transport = transport;
        this.channel = channel;
        this.role = role;
        Dispatch = new EndpointDispatch(transport.Hub, transport.Order);
    }

    public EndpointDispatch Dispatch { get; }
    public string DriverName => transport.Profile.Name;

    /// <summary>
    /// Core major in the unauthenticated batch header of the failed secure handshake, if it differs from the local one.
    /// </summary>
    public byte? PeerCore => transport.PeerCore;
    public uint StreamWindow => transport.Profile.StreamWindow;

    public byte[] GetRandomBytes()
    {
        transport.Hub.VerifyOwner();
        if (attached && registration == null)
            throw ChannelException.CreateUnavailable();
        return transport.GetRandomBytes();
    }

    public void Attach(IEndpoint endpoint, SecurityLevel? minimum, bool? signed)
    {
        var hub = transport.Hub;
        hub.VerifyOwner();
        if (attached)
            throw new InvalidOperationException("The route has already been used.");
        transport.ValidateRegistration();
        attached = true;
        var slot = transport.Endpoints.Reserve(channel, role, endpoint);
        registration = slot;
        try
        {
            // A security getter can synchronously close the channel during construction.
            secure = transport.MatchesSecurity(minimum, signed);
            if (registration == null)
                throw ChannelException.CreateUnavailable();
            if (!endpoint.IsClosed && transport.EndReason == null)
                slot.Activate(hub, secure, Start);
            // This turn publishes the close and releases the reservation even if StopAsync discards ordinary posts.
            else if (!hub.TryPost(Start, isAwaited: true))
                throw hub.CreateRefusal();
        }
        catch
        {
            registration = null;
            Dispatch.Revoke();
            slot.Cancel();
            throw;
        }
    }

    private void Start() =>
        registration?.Endpoint.Start(secure ? transport.EndReason : ErrorCode.Insecure);

    public void Detach()
    {
        transport.Hub.VerifyOwner();
        var slot = registration;
        if (slot == null)
            return;
        registration = null;
        var failure = new CallbackFailure();
        if (activeFrame is long number)
            failure.Invoke(() => CancelFrame(number));
        if (wait != null)
            failure.Invoke(wait.Dispose);
        failure.Invoke(Dispatch.Revoke);
        failure.Invoke(slot.Release);
        failure.ThrowOnFailure();
    }

    public void CheckShutdown()
    {
        transport.Hub.VerifyOwner();
        transport.Endpoints.CheckShutdown();
    }

    public void RecordMalformedSlice()
    {
        transport.Hub.VerifyOwner();
        if (registration?.IsRoutable == true)
            transport.Monitor?.Metrics?.RecordMalformedSlice();
    }
}
