#nullable enable
namespace Typeport.Duplex.Strategy;

/// <summary>
/// The keyed output of one connection. After the connection ends, <see cref="Bind"/> and <see cref="Submit"/> throw,
/// <see cref="Invalidate"/> returns false and <see cref="Flush"/> has no effect, even if a later connection reuses its number.
/// </summary>
public interface IDeliverySender<in TMessage, in TType>
{
    uint Connection { get; }

    SendSession Session { get; }

    long MaxMessage { get; }

    bool IsCurrent { get; }

    void Bind<TStrategy, TOptions>(TType type, TOptions options)
        where TStrategy : class, IDeliveryStrategy<TOptions>;

    DeliveryStatus Submit(TMessage message);

    bool Invalidate(TType type, uint key);

    void Flush();
}
