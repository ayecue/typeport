using Typeport.Duplex.Client.Driver.Stream.Tests.Support;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Login.Client;

namespace Typeport.Duplex.Client.Driver.Stream.Tests;

public class RustProviderTests
{
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public Task should_retry_on_listen_after_login_and_recover_health_on_pong(bool secure) =>
        RustProviderSetup.RunAsync(
            secure,
            async peer =>
            {
                var token = TestContext.Current.CancellationToken;
                var handshake = peer.OpenAsync(transport => new UserChannel(
                    transport,
                    new UserRouter(),
                    new ChannelOptions { WithoutHealthCheck = true }
                ));
                var denied = await peer.OpenAsync(transport => new MemberChannel(
                    transport,
                    new Credentials("ada", "wrong")
                ));
                Assert.Equal(ErrorCode.Denial, denied.CloseReason);
                Assert.Equal(Denial.WrongToken, denied.Denial);
                Assert.Null(denied.Ack);
                Assert.False(handshake.IsCompleted);

                var member = await peer.LoginAsync();
                Assert.NotNull((await handshake).Connection);
                var recovered = new TaskCompletionSource(
                    TaskCreationOptions.RunContinuationsAsynchronously
                );
                var health = await peer.InvokeAsync(() =>
                {
                    member.OnHealth += status =>
                    {
                        if (status == Health.Healthy)
                            recovered.TrySetResult();
                    };
                    // Force the missed checks in one turn, before the peer's Pong can be dispatched.
                    for (var i = 0; i <= HealthCheck.Default.UnhealthyThreshold; i++)
                        member.RunHealthCheck();
                    return member.Health;
                });
                Assert.Equal(Health.Unhealthy, health);
                await recovered.Task;
                Assert.Equal(Health.Healthy, await peer.InvokeAsync(() => member.Health));
                Assert.Equal(
                    "ada",
                    await peer.InvokeAsync(() => member.WhoamiAsync(new Whoami(), token)).Unwrap()
                );
            }
        );

    [Fact]
    public Task should_close_an_incompatible_ack_then_negotiate_the_provider_minor() =>
        RustProviderSetup.RunAsync(
            false,
            async peer =>
            {
                await peer.LoginAsync();
                var incompatible = await peer.OpenAsync(transport => new NextMinorChannel(
                    transport,
                    compatible: false
                ));
                Assert.Equal(ErrorCode.VersionMismatch, incompatible.CloseReason);
                Assert.Null(incompatible.VersionRefusal);
                Assert.Null(incompatible.Connection);

                var compatible = await peer.OpenAsync(transport => new NextMinorChannel(
                    transport,
                    compatible: true
                ));
                Assert.Equal(Calculation.Definition.Version, compatible.Version);
                Assert.NotNull(compatible.Connection);
            }
        );

    [Fact]
    public Task should_time_out_while_the_login_decision_is_pending() =>
        RustProviderSetup.RunAsync(
            false,
            async peer =>
            {
                MemberChannel? member = null;
                var handshake = peer.OpenAsync(transport =>
                    member = new MemberChannel(transport, new Credentials("stall", ""))
                );
                await peer.WaitForPendingOpenAsync();
                await peer.InvokeAsync(() =>
                {
                    for (var i = 0; i <= HealthCheck.Default.CloseThreshold; i++)
                        member!.RunHealthCheck();
                    return member!.CloseReason;
                });
                Assert.Equal(ErrorCode.Timeout, (await handshake).CloseReason);
            }
        );

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public Task should_confirm_the_first_call_while_the_pending_limit_is_full(bool secure) =>
        RustProviderSetup.RunAsync(
            secure,
            async peer =>
            {
                var token = TestContext.Current.CancellationToken;
                var router = new ConfirmationRouter();
                await peer.LoginAsync();
                var user = await peer.OpenAsync(transport => new UserChannel(
                    transport,
                    router,
                    new ChannelOptions { MaxPending = 1 }
                ));
                var addition = await peer.InvokeAsync(() => user.AddAsync(new Add(17, 25), token));
                Assert.Equal("add 17 and 25?", await router.Question.Task);
                Assert.False(addition.IsCompleted);
                var excess = await peer.InvokeAsync(() =>
                    user.DivideAsync(new Divide(1, 0), token)
                );
                var rejection = await Assert.ThrowsAsync<ChannelException>(() => excess);
                Assert.Equal(ErrorCode.Overload, rejection.Code);
                router.Confirmation.SetResult(true);
                Assert.Equal(42, await addition);

                var failed = await peer.InvokeAsync(() => user.DivideAsync(new Divide(7, 0), token))
                    .Unwrap();
                Assert.Equal(DivisionFailure.ByZero, failed.Failure);
                var division = await peer.InvokeAsync(() =>
                        user.DivideAsync(new Divide(7, 3), token)
                    )
                    .Unwrap();
                var quotient = Assert.IsType<Quotient.WithRemainder>(division.Value);
                Assert.Equal(2, quotient.Value);
                Assert.Equal(1, quotient.Remainder);
            }
        );

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public Task should_relay_count_to_sum_across_multiple_credit_windows(bool secure) =>
        RustProviderSetup.RunAsync(
            secure,
            async peer =>
            {
                var token = TestContext.Current.CancellationToken;
                await peer.LoginAsync();
                var user = await peer.OpenAsync(transport => new UserChannel(
                    transport,
                    new UserRouter(),
                    new ChannelOptions { StreamWindow = 2 }
                ));
                using var count = await peer.InvokeAsync(() => user.Count(new Count(33), token));
                Assert.Equal(Phase.Active, await count.Start);
                using var sum = await peer.InvokeAsync(() => user.Sum(new Sum(), token));
                Assert.False(count.Result.IsCompleted);
                for (uint number = 1; number <= 33; number++)
                {
                    var item = await count.ReadAsync();
                    Assert.Equal(number, item.Value);
                    await sum.Writer.WriteAsync(item.Value);
                }
                await sum.Writer.FinishAsync();
                Assert.False((await count.ReadAsync()).HasValue);
                Assert.Equal(561UL, await count.Result);
                Assert.Equal(561, await sum.Result);
            }
        );

    [Fact]
    public Task should_cancel_a_blocked_download_and_time_out_an_idle_upload() =>
        RustProviderSetup.RunAsync(
            false,
            async peer =>
            {
                var token = TestContext.Current.CancellationToken;
                await peer.LoginAsync();
                var user = await peer.OpenAsync(transport => new UserChannel(
                    transport,
                    new UserRouter(),
                    new ChannelOptions { StreamWindow = 1 }
                ));
                var count = await peer.InvokeAsync(() => user.Count(new Count(10), token));
                Assert.Equal(Phase.Active, await count.Start);
                Assert.False(count.Result.IsCompleted);
                count.Dispose();
                await Assert.ThrowsAnyAsync<OperationCanceledException>(() => count.Result);

                using var sum = await peer.InvokeAsync(() => user.Sum(new Sum(), token));
                await sum.Writer.WriteAsync(10);
                var error = await Assert.ThrowsAsync<ChannelException>(() => sum.Result);
                Assert.Equal(ErrorCode.Timeout, error.Code);
                var division = await peer.InvokeAsync(() =>
                        user.DivideAsync(new Divide(1, 0), token)
                    )
                    .Unwrap();
                Assert.Equal(DivisionFailure.ByZero, division.Failure);
            }
        );
}
