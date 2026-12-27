#nullable enable
using System;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ReceiveWindow
{
    private const uint ByteLimit = 1024 * 1024;
    private readonly uint maximum;
    private readonly bool measure;
    private readonly ExchangeEntry entry;
    private readonly Obligation credit;
    private readonly bool response;
    private uint largest;
    private uint target;
    private uint outstanding = 1;
    private uint bufferedItems;
    private bool closed;

    public ReceiveWindow(ExchangeEntry entry, StreamType stream, bool response)
    {
        this.entry = entry;
        this.response = response;
        maximum = Math.Max(1u, entry.Store.Settings.StreamWindow);
        target = GetWindow(stream.ItemSize ?? 4096);
        measure = stream.ItemSize == null;
        credit = new Obligation(
            entry,
            response ? FrameKind.ResponseCredit : FrameKind.MessageCredit
        );
    }

    private uint GetWindow(uint bytes) =>
        Math.Min(maximum, Math.Max(1u, ByteLimit / Math.Max(1u, bytes)));

    public void Grant()
    {
        if (closed || target <= outstanding)
            return;
        var count = target - outstanding;
        outstanding = target;
        credit.Request(count);
    }

    // A request and its early items can arrive together before handler dispatch.
    public bool TryReceive(uint bytes)
    {
        var allowance = entry is Inbound { IsResponding: false } ? target : outstanding;
        if (closed || bufferedItems >= allowance)
            return false;
        bufferedItems++;
        if (measure && bytes > largest)
            largest = bytes;
        if (response && bufferedItems >= outstanding)
            entry.SuspendTimeout();
        return true;
    }

    public void Consume()
    {
        if (closed)
            return;
        bufferedItems--;
        outstanding--;
        if (largest != 0)
            target = GetWindow(largest);
        if (outstanding <= target / 2)
            Grant();
        if (response && bufferedItems < outstanding)
            entry.ResumeTimeout();
    }

    public void Close()
    {
        closed = true;
        credit.Discard();
    }
}
