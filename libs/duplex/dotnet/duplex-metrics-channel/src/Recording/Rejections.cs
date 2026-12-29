#nullable enable
using System.Runtime.CompilerServices;
using System.Threading;

namespace Typeport.Duplex.Internal.Diagnostics.Channel;

/// <summary>
/// Counts a rejection once, however many operations, channels and hubs it passes through. References it weakly.
/// </summary>
internal static class RejectionTable
{
    private static readonly ConditionalWeakTable<object, Claim> claims = new();

    public static bool TryClaim(object rejection) =>
        claims.GetValue(rejection, _ => new Claim()).TryTake();

    private sealed class Claim
    {
        private int isTaken;

        public bool TryTake() => Interlocked.Exchange(ref isTaken, 1) == 0;
    }
}
