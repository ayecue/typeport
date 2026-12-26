#nullable enable
using System;

namespace Typeport.Duplex.Strategy;

public interface IOffer
{
    object Binding { get; }
    uint Key { get; }
    int Bytes { get; }
    long Now { get; }

    /// <summary>
    /// Request storage once during Offer, optionally replacing a pending handle for this binding and key.
    /// The writer calls commit synchronously after Offer returns and final admission succeeds. Publish the
    /// handle, deadline and readiness there. Do not reenter the transport from commit.
    /// </summary>
    void Store(Action<object> commit, object? previous = null);

    Exception Reject();
    Exception Unavailable();
}
