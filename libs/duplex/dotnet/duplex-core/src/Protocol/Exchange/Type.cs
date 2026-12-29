#nullable enable
using System;

namespace Typeport.Duplex;

public sealed class ExchangeType
{
    public ExchangeType(
        uint? timeout,
        StreamType? requestStream,
        StreamType? responseStream,
        PayloadType? responseEnd,
        PayloadType? failure
    )
    {
        if (responseStream == null && responseEnd == null)
            throw new ArgumentException("Missing response payload.");
        if (responseStream != null && responseEnd != null)
            throw new ArgumentException("A streamed response declares its end on the stream.");
        Timeout = timeout;
        RequestStream = requestStream;
        ResponseStream = responseStream;
        ResponseEnd = responseStream == null ? responseEnd : responseStream.End;
        Failure = failure;
    }

    public uint? Timeout { get; }

    public StreamType? RequestStream { get; }

    public StreamType? ResponseStream { get; }

    public PayloadType? ResponseEnd { get; }

    public PayloadType? Failure { get; }
}
