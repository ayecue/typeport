#nullable enable
namespace Typeport.Duplex.Internal.Diagnostics.Network;

internal static class Counter
{
    public const long Limit = long.MaxValue;

    public static void Add(ref long value, long amount = 1) =>
        value = value > Limit - amount ? Limit : value + amount;
}
