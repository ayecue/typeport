#nullable enable
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Provider.Batches;

internal sealed class PendingProvider
{
    private readonly VersionNumber version;

    public PendingProvider(VersionNumber version) => this.version = version;

    public PendingEncoding Select(MessageType type, SendSession session)
    {
        if (session.Major != version.Major || type.Since > session.Minor)
            return PendingEncoding.Unavailable;
        return session.Minor >= version.Minor ? PendingEncoding.Copy : PendingEncoding.Encode;
    }
}
