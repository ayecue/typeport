#nullable enable
using System;
using Typeport.Duplex.Internal.Channel;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Integration;

/// <summary>One synchronous turn for the captured destination. No capacity is reserved across callbacks.</summary>
public sealed class ControlTransition
{
    private readonly EndpointPolicy policy;
    private readonly EndpointAttempt attempt;
    private bool expired;
    private bool consumed;
    internal bool IsCommitted { get; private set; }

    internal ControlTransition(EndpointPolicy policy, EndpointAttempt attempt)
    {
        this.policy = policy;
        this.attempt = attempt;
    }

    internal void Expire() => expired = true;

    public bool IsCurrent() => attempt.IsCurrent() && !expired;

    public bool HasCapacity() =>
        IsCurrent() && !consumed && policy.Output.HasCapacity() && IsCurrent();

    public byte[] GetRandomBytes()
    {
        if (!IsCurrent() || consumed || policy.Role != Role.Provider)
            throw new InvalidOperationException("Expired transition");
        return policy.Output.Route.GetRandomBytes();
    }

    public HandshakeMessage AssignConnection(HandshakeMessage reply, uint connection)
    {
        if (
            !IsCurrent()
            || consumed
            || connection == 0
            || reply.Connection != 0
            || reply.Kind != FrameKind.Ack
            || reply.AttemptIdentity != attempt.Identity
        )
            throw new InvalidOperationException("No matching acknowledgment");
        return new HandshakeMessage(
            policy,
            new Control(FrameKind.Ack)
            {
                Id = reply.Id,
                Core = reply.Core,
                Protocol = reply.Protocol,
                Connection = connection,
                Fingerprint = reply.Fingerprint,
                Deprecation = reply.Control.Deprecation,
                Payload = reply.Control.Payload,
            },
            attempt,
            reply.Migration
        );
    }

    public ControlResult TryCommit(HandshakeMessage message)
    {
        if (!IsCurrent() || consumed || message.Owner != policy || message.Id != attempt.Id)
            return ControlResult.Stale;
        if (
            policy.Role == Role.Client
                ? message != attempt.Open
                : message.AttemptIdentity != attempt.Identity
        )
            return ControlResult.Stale;
        consumed = true;
        ActiveSession? session = null;
        if (message.Kind == FrameKind.Ack)
        {
            var open = attempt.Open;
            var targetProtocol = message.Migration?.OlderBinding.Definition ?? policy.Protocol;
            if (
                message.Connection == 0
                || !policy.Supports(
                    message.Core,
                    message.Protocol,
                    message.Fingerprint,
                    targetProtocol
                )
                || message.Core.Major != open.Core.Major
                || message.Core.Minor > open.Core.Minor
                || message.Protocol.Major != open.Protocol.Major
                || message.Protocol.Minor > open.Protocol.Minor
            )
                return ControlResult.Stale;
            session = new ActiveSession(message, open.Protocol, policy.Settings.Codec.PayloadCodec);
        }
        var state =
            message.Kind == FrameKind.Refuse ? policy.Lifecycle.GetHandshakeState() : default;
        if (!IsCurrent())
            return ControlResult.Stale;
        var minor = session?.Core.Minor ?? BinaryWriter.NewestMinor;
        if (!policy.Output.TryBeginControl(0, minor, true, out var frame))
            return IsCurrent() ? ControlResult.Blocked : ControlResult.Stale;
        using (frame)
        {
            if (!IsCurrent())
                return ControlResult.Stale;
            frame.Encoder.WriteControl(message.Control);
            frame.CommitStorage();
            IsCommitted = true;
            // Publish before the flush: the driver can synchronously repeat this Open or end the session.
            if (session != null)
                policy.Lifecycle.Install(session);
            else if (message.Kind == FrameKind.Refuse)
            {
                policy.Revoke();
                policy.Lifecycle.Monitor?.HandleRefusal(state, message.Reason);
            }
            if (session == null)
                frame.ScheduleFlush();
            else
            {
                // The driver can throw after storage commit. Report both failures in callback order.
                var failure = new CallbackFailure();
                try
                {
                    frame.ScheduleFlush();
                }
                catch (Exception error)
                {
                    failure.Add(error);
                }
                failure.Invoke(() => policy.Lifecycle.FinishAcceptance(session));
                failure.ThrowOnFailure();
            }
        }
        return ControlResult.Committed;
    }
}
