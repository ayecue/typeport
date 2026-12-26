#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Network;

internal sealed class DriverReceiver : IDriverReceiver
{
    private readonly Transport transport;

    public DriverReceiver(Transport transport) => this.transport = transport;

    public Hub Hub => transport.Hub;

    public void Receive(byte[] record) => transport.Receive(record);

    public void CompleteWrite(ulong sequence)
    {
        if (Hub.IsCurrent)
            transport.CompleteWrite(sequence);
        else
            Hub.Post(() => transport.CompleteWrite(sequence));
    }

    public void ResumeWrites() => transport.ResumeWrites();

    public void Disconnect(ErrorCode reason, FailureCategory? failure) =>
        transport.Disconnect(reason, failure);

    public bool PostDisconnect(ErrorCode reason, FailureCategory? failure) =>
        Hub.PostCleanup(() => Disconnect(reason, failure));

    public bool PostEndOfStream() => transport.PostEndOfStream();
}
