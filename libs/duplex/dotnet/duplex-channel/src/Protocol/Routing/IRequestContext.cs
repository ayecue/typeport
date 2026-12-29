using System;
using System.Threading;
using System.Threading.Tasks;

namespace Typeport.Duplex;

public interface IRequestContext<TResult>
{
    CancellationToken Cancellation { get; }

    ValueTask<TResult> RespondWith(Func<TResult> build);
}
