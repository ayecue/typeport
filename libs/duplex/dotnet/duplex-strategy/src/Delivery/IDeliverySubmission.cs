#nullable enable
using System;

namespace Typeport.Duplex.Strategy;

public interface IDeliverySubmission
{
    object Binding { get; }
    uint Key { get; }
    int Bytes { get; }
    long Now { get; }

    /// <summary>
    /// Request storage once during Submit, optionally replacing a pending handle for this binding and key.
    /// The writer calls commit synchronously after Submit returns and the final storage check succeeds. Publish the
    /// handle, deadline and readiness there. Do not reenter the transport from commit.
    /// </summary>
    void Store(Action<object> commit, object? previous = null);

    Exception Reject();
    Exception CreateUnavailable();
}
