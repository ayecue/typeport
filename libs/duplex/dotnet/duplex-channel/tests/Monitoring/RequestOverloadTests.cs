using Typeport.Duplex.Tests.Support;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests.Monitoring;

public class RequestOverloadTests
{
    [Fact]
    public async Task should_count_a_request_above_the_local_limit()
    {
        var fixture = new RequestOverloadSetup();
        fixture.handlers.OnAdd = _ => new(new TaskCompletionSource<long>().Task);
        var peers = fixture.Connect(new() { WithoutHealthCheck = true, MaxPending = 1 });
        _ = peers.UserChannel.AddAsync(new Add(1, 2), Token);

        await AssertOverload(peers.UserChannel.AddAsync(new Add(1, 2), Token));

        RequestOverloadSetup.AssertCounts(peers, client: 1, provider: 0);
    }

    [Fact]
    public async Task should_not_count_a_rejection_by_the_peer()
    {
        var fixture = new RequestOverloadSetup();
        fixture.handlers.OnAdd = _ => new(new TaskCompletionSource<long>().Task);
        var peers = fixture.Connect(new() { WithoutHealthCheck = true, MaxActive = 1 });
        _ = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        var refused = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        peers.Hub.RunReadyWork();

        await AssertOverload(refused);

        RequestOverloadSetup.AssertCounts(peers, client: 0, provider: 0);
    }

    [Fact]
    public async Task should_count_a_failed_stream_write_once()
    {
        var fixture = new RequestOverloadSetup();
        var peers = fixture.Connect(
            new() { WithoutHealthCheck = true, MaxMessage = RequestOverloadSetup.MaxStreamMessage }
        );
        using var sum = peers.UserChannel.Sum(new Sum(), Token);

        await AssertOverload(sum.Writer.WriteAsync(RequestOverloadSetup.LargeItem).AsTask());
        await AssertOverload(sum.Result);

        RequestOverloadSetup.AssertCounts(peers, client: 1, provider: 0);
    }

    [Fact]
    public async Task should_count_a_response_on_the_side_that_cannot_send_it()
    {
        var fixture = new RequestOverloadSetup();
        fixture.handlers.OnAdd = _ => new(long.MaxValue);
        var peers = fixture.Connect(
            new()
            {
                WithoutHealthCheck = true,
                MaxMessage = RequestOverloadSetup.MaxResponseMessage,
            }
        );

        var result = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        peers.Hub.RunReadyWork();

        await AssertOverload(result);
        RequestOverloadSetup.AssertCounts(peers, client: 0, provider: 1);
    }

    [Fact]
    public async Task should_not_count_a_rejection_the_application_throws()
    {
        var fixture = new RequestOverloadSetup();
        fixture.handlers.OnAdd = context =>
            context.RespondWith(() => throw ChannelException.CreateRejection(ErrorCode.Overload));
        var peers = fixture.Connect(new() { WithoutHealthCheck = true });

        var result = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        peers.Hub.RunReadyWork();

        await AssertOverload(result);
        RequestOverloadSetup.AssertCounts(peers, client: 0, provider: 0);
    }

    [Fact]
    public async Task should_count_items_beyond_the_receive_window()
    {
        var fixture = new RequestOverloadSetup();
        var peers = fixture.Connect(new() { WithoutHealthCheck = true, StreamWindow = 1 });
        peers.Caller.Remote = null;
        using var count = peers.UserChannel.Count(new Count(2), Token);
        peers.Caller.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Provider,
                peers.UserChannel.Connection!.Value,
                (_, encoder) =>
                {
                    encoder.WriteSegment(
                        FrameKind.ResponseStart,
                        0,
                        body => CountCodec.ResponseStartOperations.WriteValue(Phase.Active, body)
                    );
                    for (var item = 1u; item <= 2; item++)
                        encoder.WriteSegment(
                            FrameKind.ResponseItem,
                            0,
                            body => CountCodec.ResponseItemOperations.WriteValue(item, body)
                        );
                }
            )
        );
        peers.Hub.RunReadyWork();

        await AssertOverload(count.Result);

        RequestOverloadSetup.AssertCounts(peers, client: 1, provider: 0);
    }

    [Theory]
    [InlineData(FrameKind.ResponseEnd)]
    [InlineData(FrameKind.Failure)]
    public async Task should_count_an_oversized_end_of_a_request_once(FrameKind kind)
    {
        var fixture = new RequestOverloadSetup();
        var peers = fixture.Connect(
            new()
            {
                WithoutHealthCheck = true,
                MaxMessage = 64,
                StreamWindow = 1,
            }
        );
        using var sum = peers.UserChannel.Sum(new Sum(), Token);
        await sum.Writer.WriteAsync(1);
        var blocked = sum.Writer.WriteAsync(2).AsTask();
        var body = new BinaryWriter();
        body.WriteU32(0);
        body.WriteU32((uint)ErrorCode.Denial);
        body.WriteRaw(new byte[100]);
        var batch = RequestOverloadSetup.Encode(
            peers,
            (writer, encoder) =>
                TestFrames.WriteRawFrame(writer, encoder, (uint)kind, body.ToArray())
        );

        peers.Caller.Transport.Receive(batch);
        peers.Caller.Transport.Receive(batch);
        peers.Hub.RunReadyWork();

        await AssertOverload(sum.Result);
        await AssertOverload(blocked);
        RequestOverloadSetup.AssertCounts(peers, client: 1, provider: 0);
    }

    [Fact]
    public async Task should_not_count_a_failure_the_peer_sends()
    {
        var fixture = new RequestOverloadSetup();
        var peers = fixture.Connect(new() { WithoutHealthCheck = true });
        peers.Receiver.Remote = null;
        var result = peers.UserChannel.AddAsync(new Add(1, 2), Token);

        peers.Caller.Transport.Receive(
            RequestOverloadSetup.Encode(
                peers,
                (_, encoder) => encoder.WriteRejection(0, ErrorCode.Overload, null)
            )
        );
        peers.Hub.RunReadyWork();

        await AssertOverload(result);
        RequestOverloadSetup.AssertCounts(peers, client: 0, provider: 0);
    }
}
