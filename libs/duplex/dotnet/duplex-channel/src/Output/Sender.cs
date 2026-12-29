#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Strategy;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class NotificationSender
{
    private readonly ChannelSettings settings;
    private readonly Action<(MessageType Type, Message Value), BinaryWriter> encode;
    private readonly FrameOutput output;
    private readonly RejectionWriter rejections;
    private readonly NotificationQueue notifications;
    private readonly NotificationPreparation preparation;
    private readonly NotificationDrain drain;
    public ExchangeStore Store { get; private set; } = null!;
    public int QueuedCount => notifications.Count;
    public bool HasEarlierOutput => drain.HasPending();

    public NotificationSender(
        ChannelSettings settings,
        ISendPolicy<MessageType> policy,
        ushort localMinor,
        FrameOutput output,
        CapacityRetry retry,
        RejectionWriter rejections
    )
    {
        this.settings = settings;
        encode = (message, writer) =>
            settings.Codec.EncodeMessage(message.Type, message.Value, writer);
        this.output = output;
        this.rejections = rejections;
        preparation = new NotificationPreparation(settings);
        notifications = new NotificationQueue(settings, preparation, localMinor);
        drain = new NotificationDrain(
            settings.MaxMessage,
            policy,
            localMinor,
            output,
            retry,
            rejections,
            notifications,
            preparation
        );
    }

    public void Attach(ChannelLifecycle lifecycle, Hub hub) =>
        Store = new ExchangeStore(this, lifecycle, hub, settings);

    public void ClearQueues()
    {
        notifications.Clear();
        rejections.Clear();
    }

    public void Clear(ErrorCode reason)
    {
        ClearQueues();
        var old = Store;
        Attach(old.Lifecycle, old.Hub);
        if (old.Session == null)
            old.Close(reason);
    }

    public bool DrainQueue(ChannelLifecycle lifecycle, ActiveSession session) =>
        drain.DrainQueue(lifecycle, session);

    public void Send(
        ChannelLifecycle lifecycle,
        ActiveSession? session,
        MessageType type,
        SendDescription description,
        Message message,
        Outbound? call = null
    )
    {
        if (lifecycle.GetEndReason() is ErrorCode reason)
            throw ChannelException.CreateChannelEnd(reason);
        if (session == null)
        {
            notifications.Enqueue(lifecycle, type, description, message, call);
            return;
        }
        EnsureCurrent(lifecycle, session);
        if (session.IsPreparingNotification)
        {
            if (call != null)
                throw ChannelException.CreateRejection(ErrorCode.Overload);
            AppendDuringPreparation(lifecycle, session, type, description, message);
            return;
        }
        if (drain.HasPending() || Store.Writes.HasPending)
        {
            var ready = DrainQueue(lifecycle, session);
            EnsureCurrent(lifecycle, session);
            if (!ready)
                throw ChannelException.CreateRejection(ErrorCode.Overload);
        }
        if (session.Migration is { } migration)
        {
            var olderType = migration.ResolveOlderType(type);
            if (olderType.Since > session.Protocol.Minor)
                throw ChannelException.CreateUnavailable();
            var olderMessage = migration.ConvertOutboundMessage(type, message);
            if (
                !output.TryBegin(
                    session.Connection,
                    session.Protocol.Minor,
                    settings.MaxMessage,
                    out var migratedFrame
                )
            )
            {
                EnsureCurrent(lifecycle, session);
                throw ChannelException.CreateRejection(ErrorCode.Overload);
            }
            using (migratedFrame)
            {
                if (output.QueriesDriver)
                {
                    EnsureCurrent(lifecycle, session);
                    if (drain.HasPending() || Store.Writes.HasPending)
                        throw ChannelException.CreateRejection(ErrorCode.Overload);
                }
                if (call?.IsEnded == true)
                    return;
                migratedFrame.Encoder.Validate(settings.Validates, olderType.Limit);
                migratedFrame.Encoder.WriteMessage(
                    olderType.Id,
                    call?.Id,
                    (Codec: session.OlderCodec!, Type: olderType, Value: olderMessage),
                    static (state, writer) =>
                        state.Codec.EncodeMessage(state.Type, state.Value, writer)
                );
                EnsureCurrent(lifecycle, session);
                if (call == null)
                    migratedFrame.Commit();
                else
                    call.Commit(migratedFrame);
            }
            return;
        }

        if (type.Since > session.Protocol.Minor)
            throw ChannelException.CreateUnavailable();

        byte[]? body = null;
        if (!settings.Codec.IsBinary)
        {
            CheckCapacity(lifecycle, session);
            body = preparation.Encode(type, description, message, session.Protocol.Minor);
            EnsureCurrent(lifecycle, session);
            if (drain.HasPending() || Store.Writes.HasPending)
                throw ChannelException.CreateRejection(ErrorCode.Overload);
        }
        if (
            !output.TryBegin(
                session.Connection,
                session.Protocol.Minor,
                settings.MaxMessage,
                out var frame
            )
        )
        {
            EnsureCurrent(lifecycle, session);
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        }
        using (frame)
        {
            // Only a QueuedBytes callback can change the session or queue order during TryBegin.
            if (output.QueriesDriver)
            {
                EnsureCurrent(lifecycle, session);
                if (drain.HasPending() || Store.Writes.HasPending)
                    throw ChannelException.CreateRejection(ErrorCode.Overload);
            }
            if (call?.IsEnded == true)
                return;
            if (body == null)
            {
                frame.Encoder.Validate(settings.Validates, description.BodyLimit);
                frame.Encoder.WriteMessage(
                    description.MessageId,
                    call?.Id,
                    (type, message),
                    encode
                );
                EnsureCurrent(lifecycle, session);
            }
            else
                frame.Encoder.WriteEncodedMessage(description.MessageId, call?.Id, body);
            if (call == null)
                frame.Commit();
            else
                call.Commit(frame);
        }
    }

    private static void EnsureCurrent(ChannelLifecycle sessions, ActiveSession session)
    {
        if (!sessions.IsCurrent(session))
            throw ChannelException.CreateChannelEnd(
                session.EndReason ?? sessions.GetEndReason() ?? ErrorCode.ClosedChannel
            );
    }

    // The head cannot be drained recursively while the codec is preparing it.
    // Join the same bounded FIFO only while the driver has capacity.
    private void AppendDuringPreparation(
        ChannelLifecycle sessions,
        ActiveSession session,
        MessageType type,
        SendDescription description,
        Message message
    )
    {
        if (type.Since > session.Protocol.Minor)
            throw ChannelException.CreateUnavailable();
        notifications.CheckLimit();
        CheckCapacity(sessions, session);
        var body = preparation.Encode(type, description, message, session.Protocol.Minor);
        EnsureCurrent(sessions, session);
        CheckCapacity(sessions, session);
        notifications.Append(type, description, body);
    }

    public void Defer(ActiveSession session, LinkedListNode<Obligation> node, bool cancel)
    {
        rejections.Defer(node, cancel);
        if (session.IsCheckingRejectionCapacity)
            return;
        var lifecycle = session.Exchanges.Lifecycle;
        rejections.DrainQueue(lifecycle, session);
        if (lifecycle.IsCurrent(session))
            drain.UpdateRetry(session);
    }

    private void CheckCapacity(ChannelLifecycle sessions, ActiveSession session)
    {
        var available = output.HasCapacity();
        EnsureCurrent(sessions, session);
        if (!available || rejections.HasPending())
            throw ChannelException.CreateRejection(ErrorCode.Overload);
    }

    public void Reject(
        ChannelLifecycle lifecycle,
        ActiveSession session,
        uint exchangeId,
        ErrorCode code,
        Violation? violation = null
    )
    {
        if (!lifecycle.IsCurrent(session))
            return;
        rejections.Reject(lifecycle, session, new Rejection(exchangeId, code, violation));
        if (!lifecycle.IsCurrent(session) || session.IsCheckingRejectionCapacity)
            return;
        drain.UpdateRetry(session);
    }
}
