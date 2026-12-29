using System.Net;
using Typeport.Duplex.Client.Driver.Http;
using Typeport.Duplex.IO.Http;
using Typeport.Duplex.Tests.Support;
using static Typeport.Duplex.Tests.Support.HttpSetup;

namespace Typeport.Duplex.Tests;

public sealed class DownstreamTests
{
    [Theory]
    [InlineData(true, false)]
    [InlineData(false, false)]
    [InlineData(true, true)]
    [InlineData(false, true)]
    public async Task should_end_after_heartbeats_or_duplicate_records(bool events, bool duplicate)
    {
        var mode = events ? HttpMode.Events : HttpMode.Stream;
        byte[] heartbeat = events ? ": open\n\n: alive\n\n"u8.ToArray() : [0];
        byte[] record = events ? EventReader.Encode(1, new byte[] { 7 }) : [2, 1, 7];
        var cursors = new List<string>();
        var batches = new List<byte>();
        var receiver = new Receiver { Input = batch => batches.Add(batch.Single()) };
        using var client = new HttpClient(
            new RequestHandler(
                (request, _) =>
                {
                    if (request.Method == HttpMethod.Post)
                        return Task.FromResult(Respond([]));
                    Assert.Equal(
                        TransportId,
                        request.Headers.GetValues(Headers.Transport).Single()
                    );
                    cursors.Add(request.Headers.GetValues(Headers.Received).Single());
                    if (cursors.Count > 2)
                        return Task.FromResult(new HttpResponseMessage(HttpStatusCode.NotFound));
                    var response = Respond(duplicate ? record : heartbeat);
                    response.Content.Headers.ContentType = new(mode.ContentType);
                    return Task.FromResult(response);
                }
            )
        );
        using var driver = new HttpDriver(new ClientHttpOptions(Address, mode), client);
        receiver.Hub.Start();
        try
        {
            receiver.Hub.Post(() =>
            {
                driver.Start(receiver);
                driver.Submit([9], 0);
            });
            await receiver.EndOfStream.Task.WaitAsync(
                WaitLimit,
                TestContext.Current.CancellationToken
            );
            Assert.False(receiver.Failure.Task.IsCompleted);
            Assert.Equal(duplicate ? new[] { "0", "1" } : ["0"], cursors);
            Assert.Equal(duplicate ? new byte[] { 7 } : [], batches);
        }
        finally
        {
            await receiver.Hub.StopAsync(driver.Dispose);
        }
    }

    [Fact]
    public async Task should_continue_long_polling_without_cursor_progress()
    {
        var cursors = new List<string>();
        using var client = new HttpClient(
            new RequestHandler(
                (request, _) =>
                {
                    if (request.Method == HttpMethod.Post)
                        return Task.FromResult(Respond([]));
                    cursors.Add(request.Headers.GetValues(Headers.Received).Single());
                    var status =
                        cursors.Count == 1 ? HttpStatusCode.NoContent : HttpStatusCode.NotFound;
                    return Task.FromResult(new HttpResponseMessage(status));
                }
            )
        );
        var receiver = new Receiver();
        using var driver = new HttpDriver(
            new ClientHttpOptions(Address, HttpMode.LongPoll),
            client
        );
        driver.Start(receiver);
        driver.Submit([9], 0);
        var failure = await receiver.Failure.Task.WaitAsync(
            WaitLimit,
            TestContext.Current.CancellationToken
        );
        Assert.Equal(ErrorCode.ConnectionLoss, failure.Reason);
        Assert.False(receiver.EndOfStream.Task.IsCompleted);
        Assert.Equal(new[] { "0", "0" }, cursors);
    }
}
