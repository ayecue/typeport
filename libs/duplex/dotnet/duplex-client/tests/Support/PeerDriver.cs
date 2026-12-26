using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

internal sealed class PeerDriver(Hub hub) : TestDriver
{
    public IDriverReceiver? Peer { get; set; }

    public override Submission Submit(byte[] batch, ulong sequence)
    {
        hub.Post(() => Peer!.Receive(batch));
        return Submission.Untracked;
    }

    public override byte[] GetRandomBytes() => Guid.NewGuid().ToByteArray();
}
