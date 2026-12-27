using System.Net;
using Typeport.Duplex.Client.Driver.Http;
using Typeport.Duplex.IO.Http;
using Typeport.Duplex.Tests.Support;
using static Typeport.Duplex.Tests.Support.HttpSetup;

namespace Typeport.Duplex.Tests;

public sealed class DriverTests
{
    [Fact]
    public void should_validate_setup_and_freeze_the_client_role()
    {
        Assert.Throws<ArgumentException>(() =>
            new ClientHttpOptions(new Uri("file:///local"), HttpMode.Stream)
        );
        Assert.Throws<ArgumentException>(() =>
            new ClientHttpOptions(new Uri("https://user@host/"), HttpMode.Stream)
        );
        var options = new ClientHttpOptions(Address, HttpMode.Events);
        Assert.Equal("/api/events?key=1", options.Downstream.PathAndQuery);
        using var driver = new HttpDriver(options);
        Assert.Equal(DriverRoles.Client, driver.Roles);
        Assert.Equal(Capabilities.Persistent, driver.Capabilities);
        Assert.Equal(WriteCompletion.Untracked, driver.WriteCompletion);
        Assert.Equal(16384u, driver.StreamWindow);
        Assert.Equal("sse", driver.Name);
        var receiver = new Receiver();
        driver.Start(receiver);
        Assert.Throws<InvalidOperationException>(() => driver.Start(receiver));
    }

    [Fact]
    public void should_disconnect_once_on_the_hub_when_disposed_from_another_thread()
    {
        var hub = new Hub();
        var driver = new HttpDriver(new ClientHttpOptions(Address, HttpMode.LongPoll));
        using var owner = Transport.Prepare(hub, driver);
        var shutdowns = 0;
        owner.Transport.OnShutdown += () =>
        {
            Assert.True(hub.IsCurrent);
            shutdowns++;
        };
        owner.Start();

        var thread = new Thread(driver.Dispose);
        thread.Start();
        Assert.True(thread.Join(WaitLimit));
        Assert.Null(owner.Transport.EndReason);
        hub.RunReadyWork();
        Assert.Equal(ErrorCode.ConnectionLoss, owner.Transport.EndReason);
        Assert.Equal(1, shutdowns);

        driver.Dispose();
        owner.Dispose();
        hub.RunReadyWork();
        Assert.Equal(ErrorCode.ConnectionLoss, owner.Transport.EndReason);
        Assert.Equal(1, shutdowns);
    }

    [Fact]
    public void should_preserve_owner_disposal_as_the_shutdown_reason()
    {
        var hub = new Hub();
        var driver = new HttpDriver(new ClientHttpOptions(Address, HttpMode.Events));
        var owner = Transport.Prepare(hub, driver);
        var shutdowns = 0;
        owner.Transport.OnShutdown += () => shutdowns++;
        owner.Start();
        owner.Dispose();
        hub.RunReadyWork();
        Assert.Equal(ErrorCode.ClosedChannel, owner.Transport.EndReason);
        Assert.Equal(1, shutdowns);
    }

    [Fact]
    public async Task should_count_inflight_headers_and_cancel_on_hard_limit()
    {
        var entered = new TaskCompletionSource();
        var canceled = new TaskCompletionSource();
        using var client = new HttpClient(
            new RequestHandler(
                async (_, token) =>
                {
                    using var registration = token.Register(() => canceled.TrySetResult());
                    entered.TrySetResult();
                    await Task.Delay(-1, token);
                    throw new InvalidOperationException();
                }
            )
        );
        using var driver = new HttpDriver(
            new ClientHttpOptions(Address, HttpMode.Stream, maxQueuedBytes: 3),
            client
        );
        var receiver = new Receiver();
        driver.Start(receiver);
        Assert.Equal(SubmissionKind.Untracked, driver.Submit([1, 2], 10).Kind);
        await entered.Task.WaitAsync(WaitLimit, TestContext.Current.CancellationToken);
        Assert.Equal(3, driver.QueuedBytes);
        Assert.Equal(0, driver.RecordCapacity.Available);
        Assert.Equal(ErrorCode.Overload, driver.Submit([3], 11).Reason);
        await canceled.Task.WaitAsync(WaitLimit, TestContext.Current.CancellationToken);
        Assert.Equal(0, driver.QueuedBytes);
        Assert.Equal(ErrorCode.ConnectionLoss, driver.Submit([4], 12).Reason);
        Assert.False(receiver.Failure.Task.IsCompleted);
    }

    [Theory]
    [InlineData(0, ErrorCode.ConnectionLoss, FailureCategory.Write)]
    [InlineData(302, ErrorCode.ConnectionLoss, null)]
    [InlineData(413, ErrorCode.Overload, null)]
    [InlineData(204, ErrorCode.ConnectionLoss, null)]
    public async Task should_never_retry_a_failed_post(
        int status,
        ErrorCode expected,
        FailureCategory? category
    )
    {
        var count = 0;
        using var client = new HttpClient(
            new RequestHandler(
                (_, _) =>
                {
                    Interlocked.Increment(ref count);
                    if (status == 0)
                        throw new HttpRequestException();
                    return Task.FromResult(new HttpResponseMessage((HttpStatusCode)status));
                }
            )
        );
        using var driver = new HttpDriver(
            new ClientHttpOptions(Address, HttpMode.LongPoll),
            client
        );
        var receiver = new Receiver();
        driver.Start(receiver);
        driver.Submit([1], 0);
        Assert.Equal(
            (expected, category),
            await receiver.Failure.Task.WaitAsync(WaitLimit, TestContext.Current.CancellationToken)
        );
        Assert.Equal(1, count);
        Assert.Equal(0, driver.QueuedBytes);
    }

    [Theory]
    [InlineData("invalid", false)]
    [InlineData("invalid", true)]
    [InlineData("ffffffffffffffffffffffffffffffff", true)]
    public async Task should_disconnect_on_an_invalid_or_changed_post_id(string id, bool subsequent)
    {
        var posts = 0;
        var initial = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var client = new HttpClient(
            new RequestHandler(
                async (request, cancel) =>
                {
                    if (request.Method == HttpMethod.Get)
                        await Task.Delay(-1, cancel);
                    var response = new HttpResponseMessage(HttpStatusCode.NoContent);
                    var first = ++posts == 1 && subsequent;
                    response.Headers.Add(Headers.Transport, first ? TransportId : id);
                    if (first)
                        initial.SetResult();
                    return response;
                }
            )
        );
        using var driver = new HttpDriver(
            new ClientHttpOptions(Address, HttpMode.LongPoll),
            client
        );
        var receiver = new Receiver();
        driver.Start(receiver);
        driver.Submit([1], 0);
        if (subsequent)
        {
            await initial.Task.WaitAsync(WaitLimit, TestContext.Current.CancellationToken);
            driver.Submit([2], 0);
        }
        var failure = await receiver.Failure.Task.WaitAsync(
            WaitLimit,
            TestContext.Current.CancellationToken
        );
        Assert.Equal(ErrorCode.ConnectionLoss, failure.Reason);
        Assert.Null(failure.Category);
        Assert.Equal(subsequent ? 2 : 1, posts);
    }

    [Fact]
    public async Task should_preserve_framing_failure_for_a_truncated_post_response()
    {
        using var client = new HttpClient(
            new RequestHandler(
                async (request, cancel) =>
                {
                    if (request.Method == HttpMethod.Get)
                        await Task.Delay(-1, cancel);
                    return Respond([2, 1]);
                }
            )
        );
        using var driver = new HttpDriver(
            new ClientHttpOptions(Address, HttpMode.LongPoll),
            client
        );
        var receiver = new Receiver();
        driver.Start(receiver);
        driver.Submit([1], 0);
        var failure = await receiver.Failure.Task.WaitAsync(
            WaitLimit,
            TestContext.Current.CancellationToken
        );
        Assert.Equal(ErrorCode.MalformedMessage, failure.Reason);
        Assert.Equal(FailureCategory.Framing, failure.Category);
        driver.Dispose();
        var refused = driver.Submit([2], 0);
        Assert.Equal(failure.Reason, refused.Reason);
        Assert.Equal(failure.Category, refused.Failure);
    }

    [Fact]
    public async Task should_pause_between_batches_and_share_one_cursor_for_post_and_get()
    {
        var token = TestContext.Current.CancellationToken;
        var paused = new TaskCompletionSource();
        var complete = new TaskCompletionSource();
        var polled = new TaskCompletionSource();
        var receiver = new Receiver();
        receiver.Hub.Start();
        var gets = 0;
        using var client = new HttpClient(
            new RequestHandler(
                async (request, cancel) =>
                {
                    if (request.Method == HttpMethod.Post)
                    {
                        Assert.False(request.Headers.Contains(Headers.Transport));
                        Assert.Equal("0", request.Headers.GetValues(Headers.Received).Single());
                        Assert.Equal(
                            new byte[] { 1, 9 },
                            await request.Content!.ReadAsByteArrayAsync(cancel)
                        );
                        Assert.Equal(
                            Headers.Binary,
                            request.Content.Headers.ContentType!.MediaType
                        );
                        return Respond([2, 1, 1, 2, 2, 2]);
                    }
                    Assert.Equal(
                        TransportId,
                        request.Headers.GetValues(Headers.Transport).Single()
                    );
                    if (++gets == 1)
                    {
                        await paused.Task.WaitAsync(cancel);
                        return Respond([2, 1, 1, 2, 2, 2, 2, 3, 3]);
                    }
                    if (request.Headers.GetValues(Headers.Received).Single() == "3")
                        polled.TrySetResult();
                    await Task.Delay(-1, cancel);
                    throw new InvalidOperationException();
                }
            )
        );
        using var driver = new HttpDriver(
            new ClientHttpOptions(Address, HttpMode.LongPoll),
            client
        );
        var received = new List<byte>();
        receiver.Input = batch =>
        {
            Assert.True(receiver.Hub.IsCurrent);
            received.Add(batch.Single());
            if (received.Count == 1)
            {
                ((IReadControl)driver).PauseReading();
                paused.TrySetResult();
            }
            if (received.Count == 3)
                complete.TrySetResult();
        };
        try
        {
            receiver.Hub.Post(() =>
            {
                driver.Start(receiver);
                driver.Submit([9], 0);
            });
            await paused.Task.WaitAsync(WaitLimit, token);
            Assert.Single(received);
            receiver.Hub.Post(((IReadControl)driver).ResumeReading);
            await complete.Task.WaitAsync(WaitLimit, token);
            await polled.Task.WaitAsync(WaitLimit, token);
            Assert.Equal(new byte[] { 1, 2, 3 }, received);
        }
        finally
        {
            await receiver.Hub.StopAsync(driver.Dispose);
        }
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task should_acknowledge_one_way_streams_without_application_output(bool events)
    {
        var token = TestContext.Current.CancellationToken;
        var mode = events ? HttpMode.Events : HttpMode.Stream;
        var receiver = new Receiver();
        receiver.Hub.Start();
        var posts = 0;
        var gets = 0;
        var acknowledged = new TaskCompletionSource(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        var delivered = new TaskCompletionSource<byte[]>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        receiver.Input = batch => delivered.TrySetResult(batch);
        using var client = new HttpClient(
            new RequestHandler(
                async (request, cancel) =>
                {
                    if (request.Method == HttpMethod.Post)
                    {
                        if (++posts == 2)
                        {
                            Assert.Equal(
                                TransportId,
                                request.Headers.GetValues(Headers.Transport).Single()
                            );
                            Assert.Equal("1", request.Headers.GetValues(Headers.Received).Single());
                            Assert.Empty(await request.Content!.ReadAsByteArrayAsync(cancel));
                            acknowledged.TrySetResult();
                        }
                        var accepted = new HttpResponseMessage(HttpStatusCode.NoContent);
                        accepted.Headers.Add(Headers.Transport, TransportId);
                        return accepted;
                    }
                    Assert.Equal("/api" + mode.Suffix + "?key=1", request.RequestUri!.PathAndQuery);
                    if (++gets > 1)
                        await Task.Delay(-1, cancel);
                    var response = Respond(
                        events ? EventReader.Encode(1, new byte[] { 7 }) : [0, 2, 1, 7]
                    );
                    response.Content.Headers.ContentType = new(mode.ContentType);
                    return response;
                }
            )
        );
        using var driver = new HttpDriver(new ClientHttpOptions(Address, mode), client);
        try
        {
            receiver.Hub.Post(() =>
            {
                driver.Start(receiver);
                driver.Submit([9], 0);
            });
            Assert.Equal(new byte[] { 7 }, await delivered.Task.WaitAsync(WaitLimit, token));
            await acknowledged.Task.WaitAsync(WaitLimit, token);
            Assert.Equal(2, posts);
        }
        finally
        {
            await receiver.Hub.StopAsync(driver.Dispose);
        }
    }
}
