#nullable enable
namespace Typeport.Duplex.Integration;

public interface IEndpoint
{
    bool IsClosed { get; }

    void Start(ErrorCode? failure);

    bool HasPendingPeerClose { get; }

    void Receive(InboundSlice slice);

    void HandleDisconnect();

    void Close(ErrorCode reason);
}
