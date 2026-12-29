#nullable enable
using System;

namespace Typeport.Duplex.Integration;

// Exception filters run before Dispose, so a synchronous driver can distinguish its
// own failure from an exception in a nested callback on either peer.
public readonly ref struct CallbackScope
{
    private readonly int entryDepth;

    [ThreadStatic]
    private static int depth;

    public static int Depth => depth;

    private CallbackScope(int entryDepth) => this.entryDepth = entryDepth;

    public static CallbackScope Enter() => new(++depth);

    public void Dispose()
    {
        if (entryDepth == 0 || entryDepth != depth)
            throw new InvalidOperationException("Callback scopes must close in reverse order.");
        depth--;
    }
}
