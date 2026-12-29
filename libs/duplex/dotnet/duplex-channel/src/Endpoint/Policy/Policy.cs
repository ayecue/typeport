#nullable enable
using System;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Protocol;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class EndpointPolicy
{
    public EndpointPolicy(
        Transport transport,
        ProtocolDefinition protocol,
        Role role,
        ChannelSetup setup,
        IEndpointHandler events
    )
    {
        Transport = transport;
        Protocol = protocol;
        Role = role;
        Lifecycle = setup.Lifecycle;
        Output = setup.Output;
        Settings = setup.Settings;
        Payloads = new HandshakePayloadCodec(Settings);
        Events = events;
        Reopens = events.Reopens;
    }

    public Transport Transport { get; }
    public ProtocolDefinition Protocol { get; }
    public Role Role { get; }
    public ChannelLifecycle Lifecycle { get; }
    public FrameOutput Output { get; }
    public ChannelSettings Settings { get; }
    public HandshakePayloadCodec Payloads { get; }
    public IEndpointHandler Events { get; }
    public bool Reopens { get; }
    public EndpointAttempt? Attempt { get; private set; }
    public long Revision { get; private set; }
    public bool IsRetiring => Lifecycle.IsReleasing() || Lifecycle.GetSession()?.PeerClose != null;
    public bool IsIdle =>
        Lifecycle.GetEndReason() == null
        && !IsRetiring
        && Lifecycle.GetSession() == null
        && Attempt == null;

    public void VerifyOwner() => Lifecycle.VerifyOwner();

    public bool Supports(VersionNumber core, VersionNumber version, uint fingerprint) =>
        Supports(core, version, fingerprint, Protocol);

    public bool Supports(
        VersionNumber core,
        VersionNumber version,
        uint fingerprint,
        ProtocolDefinition protocol
    ) =>
        core.Major == SupportedCore.Version.Major
        && core.Minor <= SupportedCore.Version.Minor
        && version.Major == protocol.Version.Major
        && version.Minor <= protocol.Version.Minor
        && protocol.GetVersion(version.Minor)?.Fingerprint == fingerprint;

    public bool CanNegotiate(HandshakeMessage open) => CanNegotiate(open, Protocol);

    public bool CanNegotiate(HandshakeMessage open, ProtocolDefinition protocol)
    {
        if (
            open.Core.Major != SupportedCore.Version.Major
            || open.Protocol.Major != protocol.Version.Major
        )
            return false;
        if (open.Protocol.Minor > protocol.Version.Minor)
            return true;
        var version = protocol.GetVersion(open.Protocol.Minor);
        return version != null && !version.Unsupported && version.Fingerprint == open.Fingerprint;
    }

    public void Prepare()
    {
        var preparation = new EndpointPreparation(this);
        try
        {
            Events.Prepare(preparation);
        }
        finally
        {
            preparation.IsComplete = true;
        }
    }

    public void RunTurn(bool isStart)
    {
        var turn = new EndpointTurn(this, isStart);
        try
        {
            if (isStart)
                Events.Start(turn);
            else
                Events.HandleRetirement(turn);
        }
        finally
        {
            turn.Expire();
        }
    }

    public void Receive(Control control, uint connection)
    {
        if (connection != 0 || Lifecycle.CloseReason != null || Transport.EndReason != null)
            return;
        if (!Accepts(control))
            return;
        var input = new HandshakeInput(this, new HandshakeMessage(this, control));
        try
        {
            Events.HandleInput(input);
        }
        catch (Exception error) when (input.Attempt?.IsCurrent() == true)
        {
            input.Attempt.Abort(error);
        }
        finally
        {
            input.Expire();
        }
    }

    private bool Accepts(Control control) =>
        control.Kind switch
        {
            FrameKind.Open => Role == Role.Provider,
            FrameKind.Listen => Attempt is HandshakeAttempt,
            FrameKind.Ack or FrameKind.Refuse => Attempt is HandshakeAttempt attempt
                && attempt.Id == control.Id,
            _ => false,
        };

    public T Begin<T>(T attempt)
        where T : EndpointAttempt
    {
        Revision++;
        Attempt = attempt;
        return attempt;
    }

    public void Revoke()
    {
        Revision++;
        Attempt?.Release();
        Attempt = null;
        Output.Retry.Cancel();
    }

    public ControlResult TryWrite(Control control, Func<bool> isCurrent)
    {
        if (!isCurrent())
            return ControlResult.Stale;
        var minor = Lifecycle.GetSession()?.Core.Minor ?? BinaryWriter.NewestMinor;
        if (!Output.TryBeginControl(0, minor, false, out var frame))
            return isCurrent() ? ControlResult.Blocked : ControlResult.Stale;
        using (frame)
        {
            if (!isCurrent())
                return ControlResult.Stale;
            frame.Encoder.WriteControl(control);
            frame.Commit();
            return ControlResult.Committed;
        }
    }
}
