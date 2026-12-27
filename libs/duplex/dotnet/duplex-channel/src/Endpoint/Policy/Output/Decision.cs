#nullable enable
using System;
using System.Threading;
using Typeport.Duplex.Internal.Channel;

namespace Typeport.Duplex.Integration;

/// <summary>A decision for one captured Open. Completion and output each have a single owner.</summary>
public sealed class DecisionAttempt : EndpointAttempt
{
    private readonly Action cancel;
    private readonly CancellationTokenRegistration stop;
    private int decisionDepth = CallbackScope.Depth;
    private int postGuard;
    private bool submitted;
    private bool decodeStarted;
    private bool decoded;
    private bool prepared;

    internal DecisionAttempt(EndpointPolicy policy, HandshakeMessage open, Action cancel)
        : base(policy, open)
    {
        this.cancel = cancel;
        stop = policy.Transport.Hub.StopToken.Register(() =>
            policy.Transport.Hub.PostCleanup(Abort)
        );
    }

    internal override void Release()
    {
        base.Release();
        stop.Dispose();
    }

    internal override void Cancel() => cancel();

    internal void Abort(Exception error)
    {
        var failure = new CallbackFailure();
        failure.Add(error);
        failure.Invoke(Abort);
        failure.ThrowOnFailure();
    }

    private void Abort()
    {
        if (!IsCurrent())
            return;
        policy.Revoke();
        Cancel();
    }

    /// <summary>Claims the asynchronous completion once, from any thread. Shutdown queues owner cleanup.</summary>
    public bool TryPost(Action completion)
    {
        if (Interlocked.Exchange(ref postGuard, 1) != 0 || IsRevoked)
            return false;
        return policy.Transport.Hub.TryPost(() =>
        {
            if (!IsCurrent() || submitted)
                return;
            decisionDepth = CallbackScope.Depth;
            try
            {
                completion();
            }
            catch (Exception error) when (IsCurrent())
            {
                Abort(error);
            }
        });
    }

    public bool CanHandleFailure() => CallbackScope.Depth == decisionDepth && IsCurrent();

    public object? DecodeOpen()
    {
        VerifyDecision();
        if (decodeStarted)
            throw new InvalidOperationException("The Open was already decoded");
        decodeStarted = true;
        var value = policy.Payloads.Decode(policy.Protocol.Handshake?.Open, Open.Control.Payload);
        decoded = true;
        return value;
    }

    public HandshakeMessage PrepareAck(
        VersionNumber core,
        VersionNumber protocol,
        uint fingerprint,
        string? deprecation,
        object? payload
    )
    {
        VerifyDecision();
        if (policy.Protocol.Handshake != null && !decoded)
            throw new InvalidOperationException("The Open has not been decoded");
        var bytes = Encode(policy.Protocol.Handshake?.Ack, payload);
        return new HandshakeMessage(
            policy,
            new Control(FrameKind.Ack)
            {
                Id = Id,
                Core = core,
                Protocol = protocol,
                Fingerprint = fingerprint,
                Deprecation = deprecation,
                Payload = bytes,
            },
            this
        );
    }

    public HandshakeMessage PrepareRefusal(
        RefusalDetails refusal,
        object? payload,
        bool encodePayload
    )
    {
        VerifyDecision();
        var bytes = encodePayload
            ? Encode(policy.Protocol.Handshake?.Refusal, payload)
            : Array.Empty<byte>();
        return new HandshakeMessage(policy, refusal.CreateControl(Id, bytes), this);
    }

    private byte[] Encode(PayloadType? type, object? value)
    {
        if (prepared)
            throw new InvalidOperationException("The application reply was already encoded");
        prepared = true;
        return policy.Payloads.Encode(type, value);
    }

    private void VerifyDecision()
    {
        if (!IsCurrent() || submitted)
            throw new InvalidOperationException("No active decision");
    }

    public void Submit(Func<ControlTransition, ControlResult> write)
    {
        if (!IsCurrent() || submitted)
            return;
        submitted = true;
        Resume(write);
    }

    private void Resume(Func<ControlTransition, ControlResult> write)
    {
        if (!IsCurrent())
            return;
        var depth = CallbackScope.Depth;
        try
        {
            var result = Execute(write);
            if (!IsCurrent())
                return;
            if (result != ControlResult.Blocked)
                throw new InvalidOperationException(
                    "The decision ended without committing a reply"
                );
            policy.Output.Retry.Schedule(() => Resume(write));
        }
        catch (Exception error)
            when (IsCurrent()
                && CallbackScope.Depth == depth
                && (
                    error is ChannelException
                    || error is InvalidOperationException
                    || error is ArgumentException
                    || error is TimeoutException
                )
            )
        {
            policy.Lifecycle.Monitor?.HandleHandshakeFailure(
                policy.Lifecycle.GetHandshakeState(),
                (error as ChannelException)?.Code
            );
            Abort();
        }
        catch (Exception error) when (IsCurrent())
        {
            policy.Lifecycle.Monitor?.HandleHandshakeFailure(
                policy.Lifecycle.GetHandshakeState(),
                null
            );
            Abort(error);
        }
    }
}
