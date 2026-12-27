namespace Typeport.Duplex.Tests;

public sealed class ExchangeTypeTests
{
    [Fact]
    public void should_reject_stream_type_without_item_payload()
    {
        var error = Assert.Throws<ArgumentNullException>(() =>
            new StreamType(null, null!, null, 0, null, null)
        );

        Assert.Equal("item", error.ParamName);
    }

    [Fact]
    public void should_store_stream_item_bounds_and_optional_payloads()
    {
        var item = new PayloadType<int>("item");
        var start = new PayloadType<string>("start");
        var end = new PayloadType<long>("end");

        var plainStream = new StreamType(null, item, null, 0, null, null);
        var fullStream = new StreamType(start, item, end, 1u, 0u, uint.MaxValue);

        Assert.Null(plainStream.Start);
        Assert.Null(plainStream.End);
        Assert.Same(item, plainStream.Item);
        Assert.Equal(0u, plainStream.MinItems);
        Assert.Null(plainStream.MaxItems);
        Assert.Null(plainStream.ItemSize);

        Assert.Same(start, fullStream.Start);
        Assert.Same(item, fullStream.Item);
        Assert.Same(end, fullStream.End);
        Assert.Equal(1u, fullStream.MinItems);
        Assert.Equal((uint?)0u, fullStream.MaxItems);
        Assert.Equal((uint?)uint.MaxValue, fullStream.ItemSize);
    }

    [Fact]
    public void should_reject_exchange_with_neither_stream_nor_unary_response()
    {
        var error = Assert.Throws<ArgumentException>(() =>
            new ExchangeType(null, null, null, null, null)
        );

        Assert.Equal("Missing response payload.", error.Message);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_reject_exchange_declaring_both_stream_and_response_end(bool streamHasEnd)
    {
        var response = new StreamType(
            null,
            new PayloadType<int>("item"),
            streamHasEnd ? new PayloadType<long>("end") : null,
            0,
            null,
            null
        );

        var error = Assert.Throws<ArgumentException>(() =>
            new ExchangeType(null, null, response, new PayloadType<bool>("unaryEnd"), null)
        );

        Assert.Equal("A streamed response declares its end on the stream.", error.Message);
    }

    [Fact]
    public void should_derive_response_end_from_response_stream()
    {
        var end = new PayloadType<long>("end");
        var response = new StreamType(null, new PayloadType<int>("item"), end, 0, null, null);
        var failure = new PayloadType<bool>("failure");

        var exchange = new ExchangeType(500u, null, response, null, failure);

        Assert.Same(response, exchange.ResponseStream);
        Assert.Same(end, exchange.ResponseEnd);
        Assert.Same(failure, exchange.Failure);
        Assert.Equal(500u, exchange.Timeout);
    }

    [Fact]
    public void should_allow_stream_with_null_end_and_no_response_end_override()
    {
        var response = new StreamType(null, new PayloadType<int>("item"), null, 0, null, null);

        var exchange = new ExchangeType(null, null, response, null, null);

        Assert.Same(response, exchange.ResponseStream);
        Assert.Null(exchange.ResponseEnd);
    }

    [Fact]
    public void should_store_unary_response_end_when_stream_is_null()
    {
        var unaryEnd = new PayloadType<string>("unaryEnd");

        var exchange = new ExchangeType(null, null, null, unaryEnd, null);

        Assert.Null(exchange.ResponseStream);
        Assert.Same(unaryEnd, exchange.ResponseEnd);
    }
}
