using System;
using System.Threading.Tasks;

namespace Typeport.Duplex;

public interface IDownload<TStart, TItem, TResult> : IStreamReader<TItem, TResult>, IDisposable
{
    Task<TStart> Start { get; }
}
