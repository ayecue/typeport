namespace Typeport.Duplex.TestSupport;

internal sealed record TestBatch(
    uint Channel,
    Role From,
    uint Connection,
    IReadOnlyList<string> Frames
)
{
    public override string ToString() =>
        $"{{ channel {Channel}, from {From}, connection {Connection}, frames [{string.Join(", ", Frames)}] }}";
}
