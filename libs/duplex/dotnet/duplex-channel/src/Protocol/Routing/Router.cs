#nullable enable
using System.Threading.Tasks;
using Typeport.Duplex.Internal.Protocol;

namespace Typeport.Duplex;

public abstract class Router
{
    public static readonly Router None = new EmptyRouter();

    public abstract void Notify(Message message);

    public virtual ValueTask<object?> DispatchAsync(Message message, IInboundRequest request) =>
        throw new UnhandledRequestException();

    protected static async ValueTask<object?> AwaitResultAsync<T>(ValueTask<T> result) =>
        await result.ConfigureAwait(false);
}
