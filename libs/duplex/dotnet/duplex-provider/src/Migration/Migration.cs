#nullable enable
using System;

namespace Typeport.Duplex;

public interface IMigrationFactory
{
    ProtocolBinding Older { get; }
    ProtocolBinding Newer { get; }
    Migration Create(MigrationContext context);
}

public abstract class Migration : IMigrationFactory
{
    protected Migration(ProtocolBinding older, ProtocolBinding newer)
    {
        Older = older ?? throw new ArgumentNullException(nameof(older));
        Newer = newer ?? throw new ArgumentNullException(nameof(newer));
    }

    public ProtocolBinding Older { get; }
    public ProtocolBinding Newer { get; }

    public abstract MessageType? GetOlderType(MessageType type);

    public abstract MessageType? GetNewerType(MessageType type);

    public abstract object? Rewrite(FrameKind segment, MessageType type, object? value);

    public virtual object? MigrateOpen(object? value) => value;

    public virtual object? MigrateAck(object? value) => value;

    public virtual object? MigrateRefusal(object? value) => value;

    public virtual bool IsIntercepted(MessageType olderType) => false;

    public virtual InterceptResult Intercept(MessageType olderType, Message message) =>
        InterceptResult.Pass;

    Migration IMigrationFactory.Create(MigrationContext context) => this;

    public static IMigrationFactory CreatePerConnection(
        ProtocolBinding older,
        ProtocolBinding newer,
        Func<MigrationContext, Migration> factory
    ) => new DelegateMigrationFactory(older, newer, factory);

    private sealed class DelegateMigrationFactory : IMigrationFactory
    {
        private readonly Func<MigrationContext, Migration> factory;

        public DelegateMigrationFactory(
            ProtocolBinding older,
            ProtocolBinding newer,
            Func<MigrationContext, Migration> factory
        )
        {
            Older = older ?? throw new ArgumentNullException(nameof(older));
            Newer = newer ?? throw new ArgumentNullException(nameof(newer));
            this.factory = factory ?? throw new ArgumentNullException(nameof(factory));
        }

        public ProtocolBinding Older { get; }
        public ProtocolBinding Newer { get; }

        public Migration Create(MigrationContext context) => factory(context);
    }
}
