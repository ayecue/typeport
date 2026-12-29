#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Duplex;

/// <summary>
/// Standalone typed builder for hand-written (stateless or per-connection stateful)
/// protocol migrations between any two majors (including direct multi-major jumps).
/// </summary>
public static class MigrationBuilder
{
    public static MigrationBuilder<Unit> From(ProtocolBinding older, ProtocolBinding newer) =>
        new MigrationBuilder<Unit>(older, newer, static _ => default);

    public static MigrationBuilder<TState> From<TState>(
        ProtocolBinding older,
        ProtocolBinding newer,
        Func<MigrationContext, TState> createState
    ) => new MigrationBuilder<TState>(older, newer, createState);
}

public sealed class MigrationBuilder<TState>
{
    private readonly ProtocolBinding older;
    private readonly ProtocolBinding newer;
    private readonly Func<MigrationContext, TState> createState;
    private Func<TState, object?, object?>? openHandler;
    private Func<TState, object?, object?>? ackHandler;
    private Func<TState, object?, object?>? refusalHandler;
    private readonly Dictionary<MessageType, MessageType> olderToNewer = new();
    private readonly Dictionary<MessageType, MessageType> newerToOlder = new();
    private readonly Dictionary<(MessageType, FrameKind), Func<TState, object?, object?>> rewrites =
        new();
    private readonly Dictionary<MessageType, Func<TState, Message, InterceptResult>> intercepts =
        new();

    internal MigrationBuilder(
        ProtocolBinding older,
        ProtocolBinding newer,
        Func<MigrationContext, TState> createState
    )
    {
        this.older = older ?? throw new ArgumentNullException(nameof(older));
        this.newer = newer ?? throw new ArgumentNullException(nameof(newer));
        this.createState = createState ?? throw new ArgumentNullException(nameof(createState));
    }

    public MigrationBuilder<TState> Open<TOlder, TNewer>(Func<TState, TOlder, TNewer> handler)
    {
        if (handler == null)
            throw new ArgumentNullException(nameof(handler));
        openHandler = (state, value) => handler(state, (TOlder)value!);
        return this;
    }

    public MigrationBuilder<TState> Ack<TNewer, TOlder>(Func<TState, TNewer, TOlder> handler)
    {
        if (handler == null)
            throw new ArgumentNullException(nameof(handler));
        ackHandler = (state, value) => handler(state, (TNewer)value!);
        return this;
    }

    public MigrationBuilder<TState> Refusal<TNewer, TOlder>(Func<TState, TNewer, TOlder> handler)
    {
        if (handler == null)
            throw new ArgumentNullException(nameof(handler));
        refusalHandler = (state, value) => handler(state, (TNewer)value!);
        return this;
    }

    public MigrationBuilder<TState> Message<TFrom, TTo>(
        MessageType olderType,
        MessageType newerType,
        Func<TState, TFrom, TTo> handler
    )
    {
        if (handler == null)
            throw new ArgumentNullException(nameof(handler));
        Pair(olderType, newerType);
        var sourceType = olderType.Sender == Role.Client ? olderType : newerType;
        rewrites[(sourceType, FrameKind.Message)] = (state, value) => handler(state, (TFrom)value!);
        return this;
    }

    public MigrationBuilder<TState> Segment<TFrom, TTo>(
        MessageType olderType,
        MessageType newerType,
        FrameKind segment,
        Func<TState, TFrom, TTo> handler
    )
    {
        if (handler == null)
            throw new ArgumentNullException(nameof(handler));
        Pair(olderType, newerType);
        var isResponse =
            segment == FrameKind.ResponseStart
            || segment == FrameKind.ResponseItem
            || segment == FrameKind.ResponseEnd
            || segment == FrameKind.Failure;
        var isUp = (olderType.Sender == Role.Client) != isResponse;
        var sourceType = isUp ? olderType : newerType;
        rewrites[(sourceType, segment)] = (state, value) => handler(state, (TFrom)value!);
        return this;
    }

    public MigrationBuilder<TState> Intercept<TOlder>(
        MessageType olderType,
        Func<TState, TOlder, InterceptResult> handler
    )
    {
        if (olderType == null)
            throw new ArgumentNullException(nameof(olderType));
        if (handler == null)
            throw new ArgumentNullException(nameof(handler));
        intercepts[olderType] = (state, message) => handler(state, (TOlder)(object)message);
        return this;
    }

    public IMigrationFactory Build()
    {
        var config = new BuiltConfig(
            openHandler,
            ackHandler,
            refusalHandler,
            new Dictionary<MessageType, MessageType>(olderToNewer),
            new Dictionary<MessageType, MessageType>(newerToOlder),
            new Dictionary<(MessageType, FrameKind), Func<TState, object?, object?>>(rewrites),
            new Dictionary<MessageType, Func<TState, Message, InterceptResult>>(intercepts)
        );
        var capturedOlder = older;
        var capturedNewer = newer;
        var capturedCreate = createState;

        return Migration.CreatePerConnection(
            capturedOlder,
            capturedNewer,
            context => new BuiltMigration(
                capturedOlder,
                capturedNewer,
                capturedCreate(context),
                config
            )
        );
    }

    private void Pair(MessageType olderType, MessageType newerType)
    {
        if (olderType == null)
            throw new ArgumentNullException(nameof(olderType));
        if (newerType == null)
            throw new ArgumentNullException(nameof(newerType));
        olderToNewer[olderType] = newerType;
        newerToOlder[newerType] = olderType;
    }

    private sealed class BuiltConfig
    {
        public BuiltConfig(
            Func<TState, object?, object?>? open,
            Func<TState, object?, object?>? ack,
            Func<TState, object?, object?>? refusal,
            Dictionary<MessageType, MessageType> olderToNewer,
            Dictionary<MessageType, MessageType> newerToOlder,
            Dictionary<(MessageType, FrameKind), Func<TState, object?, object?>> rewrites,
            Dictionary<MessageType, Func<TState, Message, InterceptResult>> intercepts
        )
        {
            Open = open;
            Ack = ack;
            Refusal = refusal;
            OlderToNewer = olderToNewer;
            NewerToOlder = newerToOlder;
            Rewrites = rewrites;
            Intercepts = intercepts;
        }

        public Func<TState, object?, object?>? Open { get; }
        public Func<TState, object?, object?>? Ack { get; }
        public Func<TState, object?, object?>? Refusal { get; }
        public Dictionary<MessageType, MessageType> OlderToNewer { get; }
        public Dictionary<MessageType, MessageType> NewerToOlder { get; }
        public Dictionary<
            (MessageType, FrameKind),
            Func<TState, object?, object?>
        > Rewrites { get; }
        public Dictionary<MessageType, Func<TState, Message, InterceptResult>> Intercepts { get; }
    }

    private sealed class BuiltMigration : Migration
    {
        private readonly TState state;
        private readonly BuiltConfig config;

        public BuiltMigration(
            ProtocolBinding older,
            ProtocolBinding newer,
            TState state,
            BuiltConfig config
        )
            : base(older, newer)
        {
            this.state = state;
            this.config = config;
        }

        public override MessageType? GetOlderType(MessageType type) =>
            config.NewerToOlder.TryGetValue(type, out var older) ? older : null;

        public override MessageType? GetNewerType(MessageType type) =>
            config.OlderToNewer.TryGetValue(type, out var newer) ? newer : null;

        public override object? MigrateOpen(object? value) =>
            config.Open != null ? config.Open(state, value) : value;

        public override object? MigrateAck(object? value) =>
            config.Ack != null ? config.Ack(state, value) : value;

        public override object? MigrateRefusal(object? value) =>
            config.Refusal != null ? config.Refusal(state, value) : value;

        public override bool IsIntercepted(MessageType olderType) =>
            config.Intercepts.ContainsKey(olderType);

        public override InterceptResult Intercept(MessageType olderType, Message message) =>
            config.Intercepts.TryGetValue(olderType, out var handler)
                ? handler(state, message)
                : InterceptResult.Pass;

        public override object? Rewrite(FrameKind segment, MessageType type, object? value) =>
            config.Rewrites.TryGetValue((type, segment), out var handler)
                ? handler(state, value)
                : throw ChannelException.CreateUnavailable();
    }
}
