#nullable enable
namespace Typeport.Duplex.Strategy;

public readonly struct SendDescription
{
    public SendDescription(uint messageId, bool isPrompt, long bodyLimit)
    {
        MessageId = messageId;
        IsPrompt = isPrompt;
        BodyLimit = bodyLimit;
    }

    public uint MessageId { get; }

    public bool IsPrompt { get; }

    /// <summary>The largest encoded body. A sender without a limit uses <see cref="long.MaxValue"/>.</summary>
    public long BodyLimit { get; }
}
