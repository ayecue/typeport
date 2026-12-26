namespace Typeport.Duplex.Diagnostics.Channel.Tests.Support;

internal sealed class EqualRejection
{
    public override bool Equals(object? other) => other is EqualRejection;

    public override int GetHashCode() => 0;
}
