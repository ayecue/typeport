namespace Typeport.Duplex;

public interface IDuplexCall<TRequestItem, TRequestEnd, TStart, TResponseItem, TResult>
    : IDownload<TStart, TResponseItem, TResult>
{
    IStreamWriter<TRequestItem, TRequestEnd> Writer { get; }
}
