#nullable enable
using System;
using Typeport.Duplex.Internal.Channel;
using Typeport.Duplex.Internal.Protocol;

namespace Typeport.Duplex.Integration;

/// <summary>One input invocation. A nested input retains its own destination and correlation.</summary>
public sealed class HandshakeInput
{
    private readonly EndpointPolicy policy;
    private readonly long revision;
    private readonly int depth = CallbackScope.Depth;
    private bool expired;
    private bool consumed;
    private bool decoded;
    private bool decodeStarted;

    internal HandshakeInput(EndpointPolicy policy, HandshakeMessage message)
    {
        this.policy = policy;
        Message = message;
        revision = policy.Revision;
    }

    internal DecisionAttempt? Attempt { get; private set; }
    public HandshakeMessage Message { get; }

    internal void Expire() => expired = true;

    public bool IsCurrent()
    {
        policy.VerifyOwner();
        return !expired
            && policy.Revision == revision
            && policy.Lifecycle.GetEndReason() == null
            && !policy.IsRetiring;
    }

    public bool IsActive => IsCurrent() && policy.Lifecycle.GetSession() != null;

    public bool IsRetiring
    {
        get
        {
            policy.VerifyOwner();
            return !expired && policy.Revision == revision && policy.IsRetiring;
        }
    }

    public DeferredInput Defer()
    {
        if (!IsRetiring || consumed || Message.Kind != FrameKind.Open)
            throw new InvalidOperationException("Only a retiring session can defer an Open");
        consumed = true;
        var generation = policy.Lifecycle.Generation;
        if (policy.Lifecycle.GetSession()?.PeerClose != null)
            generation++;
        return new DeferredInput(policy, Message.Control, generation);
    }

    public DecisionAttempt Claim(Action cancel, ISessionMigration? migration = null)
    {
        if (
            !IsCurrent()
            || consumed
            || Message.Kind != FrameKind.Open
            || !policy.IsIdle
            || !policy.CanNegotiate(Message, migration?.OlderBinding.Definition ?? policy.Protocol)
        )
            throw new InvalidOperationException("No unclaimed Open");
        consumed = true;
        Attempt = policy.Begin(new DecisionAttempt(policy, Message, cancel));
        return Attempt;
    }

    public ControlResult TryRefuse(RefusalDetails refusal)
    {
        if (!IsCurrent() || consumed || Message.Kind != FrameKind.Open)
            return ControlResult.Stale;
        consumed = true;
        return policy.TryWrite(refusal.CreateControl(Message.Id, Array.Empty<byte>()), IsCurrent);
    }

    public ControlResult TryReplay(HandshakeMessage reply)
    {
        if (
            !IsCurrent()
            || consumed
            || Message.Kind != FrameKind.Open
            || reply.Kind != FrameKind.Ack
            || reply.Id != Message.Id
            || !policy.CanNegotiate(
                Message,
                reply.Migration?.OlderBinding.Definition ?? policy.Protocol
            )
            || policy.Lifecycle.GetSession()?.Identity != reply.Identity
        )
            return ControlResult.Stale;
        consumed = true;
        return policy.TryWrite(reply.Control, IsCurrent);
    }

    // Exception filters run before a nested driver or application callback unwinds.
    public bool CanHandleFailure() => CallbackScope.Depth == depth && IsCurrent();

    public object? DecodeReply()
    {
        if (
            !IsCurrent()
            || decodeStarted
            || (Message.Kind != FrameKind.Ack && Message.Kind != FrameKind.Refuse)
        )
            throw new InvalidOperationException("No matching reply");
        decodeStarted = true;
        var handshake = policy.Protocol.Handshake;
        var value = policy.Payloads.Decode(
            Message.Kind == FrameKind.Ack ? handshake?.Ack : handshake?.Refusal,
            Message.Control.Payload
        );
        decoded = true;
        return value;
    }

    public bool TryInstall()
    {
        if (
            !IsCurrent()
            || Message.Kind != FrameKind.Ack
            || (policy.Protocol.Handshake != null && !decoded)
            || !policy.Supports(Message.Core, Message.Protocol, Message.Fingerprint)
        )
            return false;
        var session = new ActiveSession(Message, policy.Protocol.Version);
        policy.Lifecycle.Install(session);
        policy.Lifecycle.FinishAcceptance(session);
        return true;
    }

    public bool TryClose(ErrorCode reason)
    {
        if (!IsCurrent())
            return false;
        if (Message.Kind == FrameKind.Ack)
            policy.Lifecycle.CloseConnection(reason, Message.Connection);
        else if (Message.Kind == FrameKind.Refuse && reason == Message.Reason)
            policy.Lifecycle.Close(reason, false);
        else if (
            Message.Kind == FrameKind.Listen
            && Message.Core.Major != SupportedCore.Version.Major
            && reason == ErrorCode.VersionMismatch
        )
            policy.Lifecycle.Close(reason, false);
        else
            return false;
        return true;
    }
}
