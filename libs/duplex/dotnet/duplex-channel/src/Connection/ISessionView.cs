#nullable enable
namespace Typeport.Duplex.Internal.Channel;

internal interface ISessionView
{
    ActiveSession? GetSession();

    bool IsCurrent(ActiveSession session);

    long Generation { get; }

    ErrorCode? GetEndReason();
}
