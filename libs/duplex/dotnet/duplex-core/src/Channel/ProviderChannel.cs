#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.Binary.Read;
using Typeport.Typecast.Binary.Write;
using Typeport.Typedef.Core.Validation;

namespace Typeport.Duplex;

public enum Health
{
    Healthy,
    Unhealthy,
}

public sealed class ActiveConnection
{
    public ActiveConnection(
        uint connection,
        VersionNumber version,
        VersionNumber? deprecatedVersion,
        string? deprecation
    )
    {
        Connection = connection;
        Version = version;
        DeprecatedVersion = deprecatedVersion;
        DeprecationNote = deprecation;
    }

    public uint Connection { get; }

    public VersionNumber Version { get; }

    public VersionNumber? DeprecatedVersion { get; }

    public string? DeprecationNote { get; }
}

public abstract class ProviderChannel
{
    private static readonly VersionNumber CoreVersion = new VersionNumber(1, 0);
    private const uint ConnectionMultiplier = 0x93d765dd;
    private const int ConnectionRotation = 15;
    private const long CapacityRetryMilliseconds = 10;
    private const int MaxDeferredRejections = 16_384;

    private readonly Transport transport;
    private readonly ProtocolDefinition protocol;
    private readonly Router router;
    private readonly ChannelSettings settings;
    private readonly Action detach;
    private readonly Queue<(MessageType Type, byte[] Body)> queue =
        new Queue<(MessageType, byte[])>();
    private readonly Queue<Rejection> deferredRejections = new Queue<Rejection>();
    private readonly HashSet<uint> pendingExchangeIds = new HashSet<uint>();
    private IDisposable? healthCheckTimer;
    private IDisposable? capacityRetryTimer;
    private ActiveSession? active;
    private Control? ack;
    private uint missedChecks;
    private bool activitySinceCheck;
    private Health reportedHealth = Health.Healthy;
    private readonly Typecast.Stream.Read.ChunkAssembler fragments = new();
    private Typecast.Stream.Read.ChunkAssembler? handshakeFragments;

    protected ProviderChannel(
        Transport transport,
        ProtocolDefinition protocol,
        Router router,
        ChannelOptions? options
    )
    {
        if (protocol.Core.Major != CoreVersion.Major || protocol.Core.Minor > CoreVersion.Minor)
        {
            throw new ArgumentException(
                $"\"{protocol.Channel}\" builds on the core {protocol.Core}, which this duplex-core doesn't support"
            );
        }
        this.transport = transport;
        this.protocol = protocol;
        this.router = router;
        protocol.Flavours.TryGetValue(transport.Driver.Name, out var flavour);
        settings = new ChannelSettings(options ?? new ChannelOptions(), flavour);
        detach = transport.Attach(protocol.ChannelId, Role.Provider, new Endpoint(this));
        transport.Hub.Post(Start);
    }

    public uint? Connection => active?.Connection;

    public VersionNumber? Version => active?.Protocol;

    public ErrorCode? CloseReason { get; private set; }

    public Health Health =>
        active != null
        && settings.HealthCheck != null
        && missedChecks > settings.HealthCheck.UnhealthyThreshold
            ? Health.Unhealthy
            : Health.Healthy;

    public event Action<ActiveConnection>? OnAck;

    public event Action<ErrorCode>? OnEnd;

    public event Action<ErrorCode>? OnClose;

    public event Action<Health>? OnHealth;

    public void Close(ErrorCode reason = ErrorCode.ClosedChannel) => Close(reason, true);

    public void RunHealthCheck()
    {
        var healthCheck = settings.HealthCheck;
        var current = active;
        if (healthCheck == null || current == null || CloseReason != null)
        {
            return;
        }
        if (activitySinceCheck)
        {
            activitySinceCheck = false;
            return;
        }
        missedChecks++;
        if (missedChecks > healthCheck.CloseThreshold)
        {
            EndAndListen(ErrorCode.Timeout, true);
        }
        else
        {
            WriteControl(new Control(FrameKind.Ping), current.Connection);
        }
        ReportHealth();
    }

    private void RecordActivity()
    {
        activitySinceCheck = true;
        if (missedChecks == 0)
        {
            return;
        }
        missedChecks = 0;
        ReportHealth();
    }

    public void Send(Message message)
    {
        var type = message.GetMessageType();
        var inbound = protocol.Messages[(int)Role.Client];
        if (
            type.Id >= inbound.Length
            || inbound[type.Id] != type
            || type.HasResponse
            || type.HasStream
        )
        {
            throw new ArgumentException(
                $"{type} isn't a notification the client of \"{protocol.Channel}\" handles",
                nameof(message)
            );
        }
        if (CloseReason != null)
        {
            throw ChannelException.CreateChannelEnd(CloseReason.Value);
        }
        if (active == null)
        {
            if (queue.Count >= settings.MaxQueue)
            {
                throw ChannelException.CreateRejection(ErrorCode.Overload);
            }
            var writer = new BinaryWriter();
            writer.Validate(settings.Validates);
            settings.Codec.EncodeMessage(message, writer);
            queue.Enqueue((type, writer.ToArray()));
            return;
        }
        if (!SendQueue())
        {
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        }
        var frames = transport.Begin(
            GetRoute(active.Connection),
            active.Protocol.Minor,
            settings.MaxMessage
        );
        try
        {
            frames.Validate(settings.Validates, long.MaxValue);
            if (type.Since > active.Protocol.Minor)
            {
                throw ChannelException.CreateUnavailable();
            }
            frames.WriteMessage(
                type.Id,
                null,
                writer => settings.Codec.EncodeMessage(message, writer)
            );
        }
        finally
        {
            transport.Commit();
        }
    }

    private void Start()
    {
        if (CloseReason != null)
        {
            return;
        }
        var endReason = transport.MatchesSecurity(protocol)
            ? transport.EndReason
            : ErrorCode.Insecure;
        if (endReason != null)
        {
            Close(endReason.Value, false);
            return;
        }
        if (settings.HealthCheck != null)
        {
            healthCheckTimer = transport.Hub.ScheduleInterval(
                settings.HealthCheck.Interval,
                RunHealthCheck
            );
        }
        Listen();
    }

    private void Listen()
    {
        missedChecks = 0;
        activitySinceCheck = false;
        WriteControl(new Control(FrameKind.Listen), 0);
    }

    private void Close(ErrorCode reason, bool notifyRemote)
    {
        if (CloseReason != null)
        {
            return;
        }
        var connection = active?.Connection;
        active = null;
        ack = null;
        CloseReason = reason;
        if (notifyRemote && connection != null)
        {
            WriteControl(new Control(FrameKind.Close) { Reason = reason }, connection.Value);
        }
        EndConnection(connection, reason);
        transport.FlushAll();
        healthCheckTimer?.Dispose();
        healthCheckTimer = null;
        detach();
        OnClose?.Invoke(reason);
    }

    private void EndAndListen(ErrorCode reason, bool notifyRemote)
    {
        var connection = active!.Connection;
        active = null;
        ack = null;
        if (notifyRemote)
        {
            WriteControl(new Control(FrameKind.Close) { Reason = reason }, connection);
        }
        EndConnection(connection, reason);
        Listen();
    }

    private void EndConnection(uint? connection, ErrorCode reason)
    {
        CancelCapacityRetry();
        queue.Clear();
        deferredRejections.Clear();
        if (connection != null)
        {
            transport.Release(GetRoute(connection.Value));
            OnEnd?.Invoke(reason);
        }
        fragments.Clear();
        handshakeFragments = null;
        transport.RemoveFragmentMark(this);
        pendingExchangeIds.Clear();
    }

    private void ReportHealth()
    {
        var health = Health;
        if (health == reportedHealth)
        {
            return;
        }
        reportedHealth = health;
        if (active != null)
        {
            OnHealth?.Invoke(health);
        }
    }

    private void HandleControl(Control control, uint connection)
    {
        if (CloseReason != null)
        {
            return;
        }
        var current = active;
        switch (control.Kind)
        {
            case FrameKind.Open:
                Negotiate(control, current?.OpenId);
                break;
            case FrameKind.Ping when current != null && connection == current.Connection:
                RecordActivity();
                WriteControl(new Control(FrameKind.Pong), connection);
                break;
            case FrameKind.Pong when current != null && connection == current.Connection:
                RecordActivity();
                break;
            case FrameKind.Close when current != null && connection == current.Connection:
                EndAndListen(control.Reason, false);
                break;
        }
        ReportHealth();
    }

    private void Negotiate(Control open, uint? openId)
    {
        var version = protocol.Version;
        if (open.Protocol.Major != version.Major || open.Core.Major != CoreVersion.Major)
        {
            Refuse(open.Id, ErrorCode.VersionMismatch);
            return;
        }
        var info = protocol.GetVersion(open.Protocol.Minor);
        if (open.Protocol.Minor <= version.Minor && info?.Fingerprint != open.Fingerprint)
        {
            Refuse(open.Id, ErrorCode.VersionMismatch);
            return;
        }
        if (info?.Unsupported == true)
        {
            Refuse(open.Id, ErrorCode.UnsupportedVersion);
            return;
        }
        if (openId != null)
        {
            if (openId != open.Id)
            {
                Refuse(open.Id, ErrorCode.Busy);
            }
            else if (ack != null)
            {
                WriteControl(ack, 0);
            }
            return;
        }
        var isAnotherOpenPending = capacityRetryTimer != null;
        if (isAnotherOpenPending)
        {
            return;
        }
        if (!transport.HasCapacity)
        {
            RetryWithCapacity(() => Negotiate(open, null));
            return;
        }
        var negotiatedVersion = open.Protocol.SelectLowerMinor(version);
        var core = CoreVersion.SelectLowerMinor(open.Core);
        var connection = GetConnectionId(transport.Driver.GetRandomBytes());
        ack = new Control(FrameKind.Ack)
        {
            Id = open.Id,
            Connection = connection,
            Core = core,
            Protocol = negotiatedVersion,
            Fingerprint = protocol.GetVersion(negotiatedVersion.Minor)?.Fingerprint ?? 0,
            Deprecation = info?.DeprecationNote,
        };
        missedChecks = 0;
        activitySinceCheck = false;
        active = new ActiveSession(connection, open.Id, core, negotiatedVersion);
        WriteControl(ack, 0);
        SendQueue();
        OnAck?.Invoke(
            new ActiveConnection(
                connection,
                negotiatedVersion,
                info?.DeprecationNote == null ? null : open.Protocol,
                info?.DeprecationNote
            )
        );
    }

    private void Refuse(uint id, ErrorCode reason)
    {
        WriteControl(
            new Control(FrameKind.Refuse)
            {
                Id = id,
                Reason = reason,
                Core = CoreVersion,
                Protocol = protocol.Version,
                Majors = new[] { protocol.Version.Major },
            },
            0
        );
    }

    /// <summary>Returns false if notifications remain because the bytes awaiting transmission reached their limit.</summary>
    private bool SendQueue()
    {
        if (!SendDeferredRejections())
        {
            return false;
        }
        while (queue.Count > 0)
        {
            if (!transport.HasCapacity)
            {
                RetryWithCapacity(() => SendQueue());
                return false;
            }
            var (type, body) = queue.Dequeue();
            try
            {
                SendQueuedNotification(active!, type, body);
            }
            catch (Exception error) when (error is ChannelException || error is DecodeException) { }
        }
        CancelCapacityRetry();
        return true;
    }

    private void SendQueuedNotification(ActiveSession current, MessageType type, byte[] body)
    {
        var frames = transport.Begin(
            GetRoute(current.Connection),
            current.Protocol.Minor,
            settings.MaxMessage
        );
        try
        {
            if (current.Protocol.Minor >= protocol.Version.Minor)
            {
                frames.WriteEncodedMessage(type.Id, null, body);
            }
            else if (type.Since <= current.Protocol.Minor)
            {
                var message = settings.Codec.DecodeMessage(type, new BinaryReader(body));
                frames.WriteMessage(
                    type.Id,
                    null,
                    writer => settings.Codec.EncodeMessage(message, writer)
                );
            }
        }
        finally
        {
            transport.Commit();
        }
    }

    /// <summary>Polls because drivers don't report when their queued bytes decrease.</summary>
    private void RetryWithCapacity(Action task)
    {
        capacityRetryTimer ??= transport.Hub.Schedule(
            CapacityRetryMilliseconds,
            () =>
            {
                capacityRetryTimer = null;
                try
                {
                    task();
                }
                catch (ChannelException)
                {
                    // A send from an `OnAck` handler can exceed the limit again, which must not terminate the hub.
                }
            }
        );
    }

    private void CancelCapacityRetry()
    {
        capacityRetryTimer?.Dispose();
        capacityRetryTimer = null;
    }

    private static uint GetConnectionId(byte[] random)
    {
        uint hash = 0;
        for (var offset = 0; offset + 4 <= random.Length; offset += 4)
        {
            var word = (uint)(
                random[offset]
                | (random[offset + 1] << 8)
                | (random[offset + 2] << 16)
                | (random[offset + 3] << 24)
            );
            hash = unchecked((hash + word) * ConnectionMultiplier);
        }
        var id = (hash << ConnectionRotation) | (hash >> (32 - ConnectionRotation));
        return id == 0 ? 1 : id;
    }

    private SliceRoute GetRoute(uint connection) =>
        new SliceRoute(Role.Provider, protocol.ChannelId, connection);

    /// <summary>Drops the frame if the queued bytes exceed their limit.</summary>
    private void WriteControl(Control control, uint connection)
    {
        try
        {
            var frames = transport.Begin(
                GetRoute(connection),
                active?.Core.Minor ?? BinaryWriter.NewestMinor,
                long.MaxValue
            );
            try
            {
                frames.WriteControl(control);
            }
            finally
            {
                transport.Commit();
            }
        }
        catch (ChannelException) { }
    }

    private void WriteRejection(
        uint connection,
        uint exchangeId,
        ErrorCode code,
        Violation? violation = null
    )
    {
        if (active?.Connection != connection)
        {
            return;
        }
        var rejection = new Rejection(exchangeId, code, violation);
        if (SendDeferredRejections() && transport.HasCapacity)
        {
            SendRejection(rejection);
            return;
        }
        // The peer controls the number of rejections.
        if (deferredRejections.Count < MaxDeferredRejections)
        {
            deferredRejections.Enqueue(rejection);
        }
        RetryWithCapacity(() => SendQueue());
    }

    private void SendRejection(Rejection rejection)
    {
        try
        {
            var frames = transport.Begin(
                GetRoute(active!.Connection),
                active.Protocol.Minor,
                settings.MaxMessage
            );
            try
            {
                frames.WriteRejection(rejection.ExchangeId, rejection.Code, rejection.Violation);
            }
            finally
            {
                transport.Commit();
            }
        }
        catch (ChannelException) { }
    }

    /// <summary>Returns false if rejections remain because the bytes awaiting transmission reached their limit.</summary>
    private bool SendDeferredRejections()
    {
        while (deferredRejections.Count > 0)
        {
            if (!transport.HasCapacity)
            {
                RetryWithCapacity(() => SendQueue());
                return false;
            }
            SendRejection(deferredRejections.Dequeue());
        }
        return true;
    }

    private void ReadFrames(byte[] batch, int start, int end, uint connection, byte core)
    {
        var reader = new FrameReader(batch, start, end);
        try
        {
            for (; ; )
            {
                reader.CoreMinor = active?.Core.Minor ?? BinaryWriter.NewestMinor;
                reader.ProtocolMinor = active?.Protocol.Minor ?? BinaryWriter.NewestMinor;
                var frame = reader.ReadNext();
                if (frame == null)
                {
                    return;
                }
                if (frame.Kind == FrameKind.Fragment)
                {
                    HandleFragment(connection, core, frame.Bytes!, frame.Ends);
                }
                else if (
                    reader.LastFrameLength > settings.MaxMessage
                    && !FrameLayout.IsControl(frame.Kind)
                )
                {
                    if (core == CoreVersion.Major)
                    {
                        RefuseOverLimit(connection, frame.Kind, frame.Id);
                    }
                }
                else if (core == CoreVersion.Major || FrameLayout.IsStable(frame.Kind))
                {
                    HandleFrame(connection, frame);
                }
                reader.SkipFrame();
            }
        }
        catch (Exception error)
            when (error is DecodeException
                || error is ChannelException
                || error is ArgumentException
            ) { }
    }

    private void HandleFrame(uint connection, Frame frame)
    {
        if (frame.Control != null)
        {
            HandleControl(frame.Control, connection);
            return;
        }
        var current = active;
        if (CloseReason != null || current == null || connection != current.Connection)
        {
            return;
        }
        RecordActivity();
        if (frame.Kind != FrameKind.Message)
        {
            return;
        }
        var types = protocol.Messages[(int)Role.Provider];
        var type = frame.TypeId < types.Length ? types[frame.TypeId] : null;
        if (frame.Id == null)
        {
            if (type != null)
            {
                var body = frame.Body!.GetRemainder();
                transport.Enqueue(() => HandleNotification(current, type, body));
            }
            return;
        }
        var exchangeId = frame.Id.Value;
        if (pendingExchangeIds.Contains(exchangeId))
        {
            return;
        }
        if (type == null || !type.HasResponse)
        {
            WriteRejection(connection, exchangeId, ErrorCode.UnhandledMessage);
            return;
        }
        pendingExchangeIds.Add(exchangeId);
        var request = frame.Body!.GetRemainder();
        transport.Enqueue(() => RejectRequest(current, exchangeId, type, request));
    }

    private void HandleNotification(ActiveSession session, MessageType type, BinaryReader body)
    {
        if (active != session || type.Since > session.Protocol.Minor)
        {
            return;
        }
        Message message;
        try
        {
            message = ReadBody(type, body);
        }
        catch (Exception error)
            when (error is DecodeException
                || error is ChannelException
                || error is ArgumentException
            )
        {
            return;
        }
        try
        {
            router.Notify(message);
        }
        catch (ChannelException)
        {
            // A send from a handler can exceed the peer's queue limit, which must not terminate the hub.
        }
    }

    private void RejectRequest(
        ActiveSession session,
        uint exchangeId,
        MessageType type,
        BinaryReader body
    )
    {
        if (active != session || !pendingExchangeIds.Remove(exchangeId))
        {
            return;
        }
        var connection = session.Connection;
        if (type.Since > session.Protocol.Minor)
        {
            WriteRejection(connection, exchangeId, ErrorCode.UnsupportedVersion);
            return;
        }
        try
        {
            ReadBody(type, body);
        }
        catch (ChannelException error)
        {
            WriteRejection(connection, exchangeId, error.Code, error.Violation);
            return;
        }
        catch (Exception error) when (error is DecodeException || error is ArgumentException)
        {
            WriteRejection(connection, exchangeId, ErrorCode.MalformedMessage);
            return;
        }
        WriteRejection(connection, exchangeId, ErrorCode.UnhandledMessage);
    }

    private Message ReadBody(MessageType type, BinaryReader body)
    {
        if (body.UnreadLength > type.Limit)
        {
            throw ChannelException.CreateInvalid(
                new Violation(Array.Empty<uint>(), Requirement.Limit)
            );
        }
        body.Validates = true;
        Message message;
        try
        {
            message = settings.Codec.DecodeMessage(type, body);
        }
        catch (ValidationException error)
        {
            throw ChannelException.ConvertError(error);
        }
        body.VerifyEnd();
        return message;
    }

    private void HandleFragment(uint connection, byte core, byte[] bytes, bool ends)
    {
        if (connection == 0)
        {
            handshakeFragments ??= new();
            var handshake = handshakeFragments.Add(
                bytes,
                ends,
                first =>
                {
                    var header = FrameReader.ReadHead(first);
                    return header is FrameHead control && FrameLayout.IsControl(control.Kind)
                        ? control.Length
                        : null;
                }
            );
            if (handshake.Kind == Typecast.Stream.Read.ChunkOutcomeKind.Complete)
            {
                ReadFrames(handshake.Bytes!, 0, handshake.Bytes!.Length, connection, core);
            }
            return;
        }
        if (core != CoreVersion.Major || connection != active?.Connection)
        {
            return;
        }
        var isNotification = false;
        FrameHead? refusedHead = null;
        var outcome = fragments.Add(
            bytes,
            ends,
            first =>
            {
                var head = FrameReader.ReadHead(first);
                if (
                    head != null
                    && (
                        head.Value.Length <= settings.MaxMessage
                        || FrameLayout.IsControl(head.Value.Kind)
                    )
                )
                {
                    isNotification = head.Value.Kind == FrameKind.Message && head.Value.Id == null;
                    return head.Value.Length;
                }
                refusedHead = head;
                return null;
            }
        );
        switch (outcome.Kind)
        {
            case Typecast.Stream.Read.ChunkOutcomeKind.Incomplete:
                if (isNotification)
                {
                    transport.AddFragmentMark(this);
                }
                return;
            case Typecast.Stream.Read.ChunkOutcomeKind.Refusal:
                transport.RemoveFragmentMark(this);
                if (refusedHead is FrameHead head)
                {
                    RefuseOverLimit(connection, head.Kind, head.Id);
                }
                return;
        }
        var frames = outcome.Bytes!;
        transport.FillFragmentMark(this);
        ReadFrames(frames, 0, frames.Length, connection, core);
        transport.RemoveFragmentMark(this);
    }

    private void RefuseOverLimit(uint connection, FrameKind kind, uint? id)
    {
        if (
            connection == active?.Connection
            && id != null
            && kind == FrameKind.Message
            && !pendingExchangeIds.Contains(id.Value)
        )
        {
            WriteRejection(connection, id.Value, ErrorCode.Overload);
        }
    }

    private sealed class Rejection
    {
        public Rejection(uint exchangeId, ErrorCode code, Violation? violation)
        {
            ExchangeId = exchangeId;
            Code = code;
            Violation = violation;
        }

        public uint ExchangeId { get; }

        public ErrorCode Code { get; }

        public Violation? Violation { get; }
    }

    private sealed class ActiveSession
    {
        public ActiveSession(
            uint connection,
            uint openId,
            VersionNumber core,
            VersionNumber protocol
        )
        {
            Connection = connection;
            OpenId = openId;
            Core = core;
            Protocol = protocol;
        }

        public uint Connection { get; }

        public uint OpenId { get; }

        public VersionNumber Core { get; }

        public VersionNumber Protocol { get; }
    }

    private sealed class Endpoint : IEndpoint
    {
        private readonly ProviderChannel channel;

        public Endpoint(ProviderChannel channel)
        {
            this.channel = channel;
        }

        public void Receive(InboundSlice slice) =>
            channel.ReadFrames(
                slice.Batch,
                slice.Slice.Start,
                slice.Slice.End,
                slice.Connection,
                slice.Core
            );

        public void HandleDisconnect() => channel.Close(ErrorCode.ConnectionLoss, false);

        public void Close(ErrorCode reason) => channel.Close(reason);
    }
}
