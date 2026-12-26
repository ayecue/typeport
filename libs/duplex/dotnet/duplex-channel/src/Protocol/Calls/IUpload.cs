using System;
using System.Threading.Tasks;

namespace Typeport.Duplex;

public interface IUpload<TItem, TEnd, TResult> : IDisposable
{
    IStreamWriter<TItem, TEnd> Writer { get; }

    Task<TResult> Result { get; }
}
