namespace Typeport.Duplex;

public interface IInboundRequest
{
    IRequestContext<TResult> GetContext<TResult>();

    IStreamReader<TItem, TEnd> GetReader<TItem, TEnd>();

    IResponseWriter<TStart, TItem> GetWriter<TStart, TItem>();
}
