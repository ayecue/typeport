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

    public object? DecodeOpen(ISessionMigration? migration = null)
    {
        VerifyDecision();
        if (decodeStarted)
            throw new InvalidOperationException("The Open was already decoded");
        decodeStarted = true;
        object? value;
        if (migration != null)
        {
            var olderCodec = new ChannelCodec(
                migration.OlderBinding,
                policy.Settings.Codec.PayloadCodec
            );
            var raw = policy.Payloads.Decode(
                olderCodec,
                migration.OlderBinding.Definition.Handshake?.Open,
                Open.Control.Payload
            );
            value = migration.MigrateOpen(raw);
        }
        else
        {
            value = policy.Payloads.Decode(policy.Protocol.Handshake?.Open, Open.Control.Payload);
        }
        decoded = true;
        return value;
    }

    public HandshakeMessage PrepareAck(
        VersionNumber core,
        VersionNumber protocol,
        uint fingerprint,
        string? deprecation,
        object? payload,
        ISessionMigration? migration = null
    )
    {
        VerifyDecision();
        if (policy.Protocol.Handshake != null && !decoded)
            throw new InvalidOperationException("The Open has not been decoded");
        byte[] bytes;
        if (migration != null)
        {
            var olderCodec = new ChannelCodec(
                migration.OlderBinding,
                policy.Settings.Codec.PayloadCodec
            );
            var migrated = migration.MigrateAck(payload);
            bytes = Encode(olderCodec, migration.OlderBinding.Definition.Handshake?.Ack, migrated);
        }
        else
        {
            bytes = Encode(policy.Settings.Codec, policy.Protocol.Handshake?.Ack, payload);
        }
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
            this,
            migration
        );
    }

    public HandshakeMessage PrepareRefusal(
        RefusalDetails refusal,
        object? payload,
        bool encodePayload,
        ISessionMigration? migration = null
    )
    {
        VerifyDecision();
        byte[] bytes;
        if (!encodePayload)
            bytes = Array.Empty<byte>();
        else if (migration != null)
        {
            var olderCodec = new ChannelCodec(
                migration.OlderBinding,
                policy.Settings.Codec.PayloadCodec
            );
            var migrated = migration.MigrateRefusal(payload);
            bytes = Encode(
                olderCodec,
                migration.OlderBinding.Definition.Handshake?.Refusal,
                migrated
            );
        }
        else
        {
            bytes = Encode(policy.Settings.Codec, policy.Protocol.Handshake?.Refusal, payload);
        }
        return new HandshakeMessage(policy, refusal.CreateControl(Id, bytes), this);
    }

    private byte[] Encode(ChannelCodec codec, PayloadType? type, object? value)
    {
        if (prepared)
            throw new InvalidOperationException("The application reply was already encoded");
        prepared = true;
        return policy.Payloads.Encode(codec, type, value);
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
