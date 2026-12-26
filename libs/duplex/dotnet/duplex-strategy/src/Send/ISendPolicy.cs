#nullable enable
using System;

namespace Typeport.Duplex.Strategy;

/// <summary>The send decisions of one role. An implementation has no access to the connection or its output.</summary>
public interface ISendPolicy<in TType>
{
    /// <exception cref="ArgumentException">The role doesn't send <paramref name="type"/> as a notification.</exception>
    SendDescription DescribeNotification(TType type, bool isPrompt);

    /// <exception cref="ArgumentException">The role doesn't send <paramref name="type"/> as a request.</exception>
    SendDescription DescribeRequest(TType type);

    PendingEncoding SelectPending(TType type, SendSession session);

    bool SupportsSnapshot(TType type, SendSession session);
}
