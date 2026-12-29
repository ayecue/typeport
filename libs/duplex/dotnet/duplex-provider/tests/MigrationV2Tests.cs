using Typeport.Duplex;
using Typeport.Duplex.Provider.Driver.Stream;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Drivers;
using CalcClient = Typeport.Duplex.TestSupport.Calculator.Client;
using CalcV1 = Typeport.Duplex.TestSupport.Calculator.Provider;
using CalcV2 = Typeport.Duplex.TestSupport.Calculator.V2.Provider;

namespace Typeport.Duplex.Tests;

public class MigrationV2Tests
{
    [Fact]
    public async Task should_support_per_connection_state_and_legacy_interception_via_migration_builder()
    {
        var connectionSeed = 0L;
        var migration = MigrationBuilder
            .From(
                CalcV1.Calculation.Binding,
                CalcV2.Calculation.Binding,
                _ => new ConnectionState(++connectionSeed * 100)
            )
            .Message<CalcV1.Add, CalcV2.Add>(
                CalcV1.Add.MessageType,
                CalcV2.Add.MessageType,
                (state, msg) =>
                {
                    state.Calls++;
                    return new CalcV2.Add(new[] { msg.A, msg.B, state.Offset + state.Calls });
                }
            )
            .Segment<long, long>(
                CalcV1.Add.MessageType,
                CalcV2.Add.MessageType,
                FrameKind.ResponseEnd,
                (_, value) => value
            )
            .Intercept<CalcV1.Divide>(
                CalcV1.Divide.MessageType,
                (state, msg) =>
                    msg.Divisor == 0
                        ? InterceptResult.RespondFailure(CalcV1.DivisionFailure.ByZero)
                        : InterceptResult.RespondEnd(
                            new CalcV1.Quotient.Exact(msg.Dividend / msg.Divisor + state.Offset)
                        )
            )
            .Intercept<CalcV1.Count>(
                CalcV1.Count.MessageType,
                (state, msg) =>
                    InterceptResult.RespondStream(
                        CalcV1.Phase.Active,
                        Enumerable.Range(1, (int)msg.To).Select(i => (object?)(uint)i).ToArray(),
                        (ulong)state.Offset
                    )
            )
            .Build();

        var hub = new Hub();
        hub.Start();
        TcpServer? server = null;
        PreparedTransport? prepared1 = null;
        PreparedTransport? prepared2 = null;
        try
        {
            server = new TcpServer(
                hub,
                new System.Net.IPEndPoint(System.Net.IPAddress.Loopback, 0),
                transport =>
                {
                    var router = new DivisionV2Router();
                    var options = new ProviderOptions(
                        new ChannelOptions { StreamWindow = 8 },
                        [migration]
                    );
                    var channel = new CalcV2.CalculatorChannel(transport, router, options);
                    router.Channel = channel;
                    transport.OnShutdown += transport.Disconnect;
                }
            );
            server.Start();

            using var cts = new CancellationTokenSource(TimeSpan.FromSeconds(10));
            prepared1 = await TestDrivers.ConnectTcpClientAsync(
                hub,
                server.Endpoint.Port,
                cancellation: cts.Token
            );
            var client1 = await OnHubAsync(
                hub,
                () =>
                {
                    var ch = TestDrivers.AttachCalculatorClient(
                        prepared1.Transport,
                        new ConfirmationPolicy()
                    );
                    prepared1.Start();
                    return ch;
                }
            );

            // Connection 1: Offset=100, Calls=1 => 2 + 3 + 101 = 106
            Assert.Equal(
                106L,
                await await OnHubAsync(
                    hub,
                    () => client1.AddAsync(new CalcClient.Add(2, 3), cts.Token)
                )
            );
            // Intercepted legacy Divide returns Offset + Quotient directly without calling V2 router
            var div = await await OnHubAsync(
                hub,
                () => client1.DivideAsync(new CalcClient.Divide(20, 4, null), cts.Token)
            );
            Assert.False(div.IsFailure);
            Assert.Equal(105L, ((CalcClient.Quotient.Exact)div.Value).Value);
            // Intercepted failure returns legacy ByZero directly
            var fail = await await OnHubAsync(
                hub,
                () => client1.DivideAsync(new CalcClient.Divide(1, 0, null), cts.Token)
            );
            Assert.True(fail.IsFailure);
            Assert.Equal(CalcClient.DivisionFailure.ByZero, fail.Failure);
            // Intercepted stream returns start + items + end directly
            var countCall = await OnHubAsync(
                hub,
                () => client1.Count(new CalcClient.Count(3), cts.Token)
            );
            Assert.Equal(CalcClient.Phase.Active, await countCall.Start);
            var items = new List<uint>();
            while (true)
            {
                var item = await countCall.ReadAsync();
                if (!item.HasValue)
                    break;
                items.Add(item.Value);
            }
            Assert.Equal([1u, 2u, 3u], items);
            Assert.Equal(100ul, await countCall.Result);

            // Second connection gets isolated Offset=200
            prepared2 = await TestDrivers.ConnectTcpClientAsync(
                hub,
                server.Endpoint.Port,
                cancellation: cts.Token
            );
            var client2 = await OnHubAsync(
                hub,
                () =>
                {
                    var ch = TestDrivers.AttachCalculatorClient(
                        prepared2.Transport,
                        new ConfirmationPolicy()
                    );
                    prepared2.Start();
                    return ch;
                }
            );

            Assert.Equal(
                206L,
                await await OnHubAsync(
                    hub,
                    () => client2.AddAsync(new CalcClient.Add(2, 3), cts.Token)
                )
            );
        }
        finally
        {
            await hub.StopAsync(() =>
            {
                prepared1?.Dispose();
                prepared2?.Dispose();
                server?.Dispose();
            });
        }
    }

    private static Task<T> OnHubAsync<T>(Hub hub, Func<T> action)
    {
        var tcs = new TaskCompletionSource<T>(TaskCreationOptions.RunContinuationsAsynchronously);
        hub.Post(() =>
        {
            try
            {
                tcs.SetResult(action());
            }
            catch (Exception error)
            {
                tcs.SetException(error);
            }
        });
        return tcs.Task;
    }

    private sealed class ConnectionState(long offset)
    {
        public long Offset { get; } = offset;
        public long Calls { get; set; }
    }
}
