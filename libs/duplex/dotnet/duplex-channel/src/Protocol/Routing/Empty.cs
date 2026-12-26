#nullable enable
namespace Typeport.Duplex.Internal.Protocol;

internal sealed class EmptyRouter : Router
{
    internal EmptyRouter() { }

    public override void Notify(Message message) { }
}
