#nullable enable
using System;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class Credit
{
    private readonly StreamType stream;
    private readonly uint minimum;
    private readonly uint? maximum;
    private ulong count;
    private uint available = 1;

    public Credit(StreamType stream, bool validates)
    {
        this.stream = stream;
        if (!validates)
            return;
        minimum = stream.MinItems;
        maximum = stream.MaxItems;
    }

    public bool HasCredit => available != 0;
    public bool RequiresStart => stream.Start != null;

    public void Grant(uint amount) => available += Math.Min(amount, uint.MaxValue - available);

    public void ValidateItem()
    {
        if (maximum != null && count >= maximum)
            throw ChannelException.CreateInvalid(
                new Violation(Array.Empty<uint>(), Requirement.MaxLength)
            );
    }

    public void Consume()
    {
        count++;
        available--;
    }

    public void ValidateEnd()
    {
        if (count < minimum)
            throw ChannelException.CreateInvalid(
                new Violation(Array.Empty<uint>(), Requirement.MinLength)
            );
    }
}
