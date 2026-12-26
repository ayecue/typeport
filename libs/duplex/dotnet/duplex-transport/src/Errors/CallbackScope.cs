#nullable enable
using System;

namespace Typeport.Duplex.Integration;

// Exception filters run before Dispose, so a synchronous driver can distinguish its
// own failure from an exception in a nested callback on either peer.
public readonly ref struct CallbackScope
{
    private readonly int entered;

    [ThreadStatic]
    private static int depth;

    public static int Depth => depth;

    private CallbackScope(int entered) => this.entered = entered;

    public static CallbackScope Enter() => new(++depth);

    public void Dispose()
    {
        if (entered == 0 || entered != depth)
            throw new InvalidOperationException("Callback scopes must close in reverse order.");
        depth--;
    }
}
