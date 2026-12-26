using System.Diagnostics;
using System.Net;
using Typeport.Duplex.Provider.Driver.Stream.Tests.Support;
using Typeport.Duplex.Security;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Login.Client;

namespace Typeport.Duplex.Client.Driver.Stream.Tests.Support;

internal sealed class RustProviderSetup(Hub hub, PreparedTransport owner, StreamReader output)
{
    private static readonly TimeSpan WaitLimit = TimeSpan.FromSeconds(10);

    private bool started;

    internal static async Task RunAsync(bool secure, Func<RustProviderSetup, Task> test)
    {
        var start = new ProcessStartInfo(
            "cargo",
            [
                "run",
                "--quiet",
                "-p",
                "duplex-provider-driver-stream",
                "--features",
                "security",
                "--example",
                "tcp-provider",
                "--",
                secure ? "secure" : "clear",
            ]
        )
        {
            WorkingDirectory = Path.Combine(Scenario.Duplex, "rs"),
            RedirectStandardOutput = true,
            RedirectStandardError = true,
        };
        var cancellation = TestContext.Current.CancellationToken;
        using var provider = Process.Start(start)!;
        var errors = provider.StandardError.ReadToEndAsync(cancellation);
        var hub = new Hub();
        try
        {
            var output = provider.StandardOutput;
            var line = await output
                .ReadLineAsync(cancellation)
                .AsTask()
                .WaitAsync(RustSetup.WaitLimit, cancellation);
            Assert.NotNull(line);
            var endpoint = new IPEndPoint(IPAddress.Loopback, int.Parse(line));
            using var driver = await ClientStreamDriver.ConnectAsync(endpoint, cancellation);
            var security = secure
                ? new NoiseSecurity(
                    SecurityRole.Initiator,
                    RustSetup.UserIdentity,
                    NoiseSecurity.CreatePinnedKeyVerifier(
                        NoiseSecurity.DerivePublicKey(RustSetup.ProviderIdentity)
                    ),
                    signsBatches: true
                )
                : null;
            hub.Start();
            var owner = await InvokeAsync(hub, () => driver.Prepare(hub, security: security));
            await test(new RustProviderSetup(hub, owner, output))
                .WaitAsync(WaitLimit, cancellation);
            driver.Dispose();
            await provider.WaitForExitAsync(cancellation).WaitAsync(WaitLimit, cancellation);
            Assert.Equal(0, provider.ExitCode);
        }
        finally
        {
            hub.Stop();
            if (!provider.HasExited)
                provider.Kill(entireProcessTree: true);
            TestContext.Current.TestOutputHelper!.WriteLine(await errors);
        }
    }

    internal async Task<MemberChannel> LoginAsync()
    {
        var member = await OpenAsync(transport => new MemberChannel(
            transport,
            new Credentials("ada", "t0k")
        ));
        Assert.Equal("hello, ada", member.Ack?.Greeting);
        return member;
    }

    internal Task<T> OpenAsync<T>(Func<Transport, T> create)
        where T : ClientChannel =>
        InvokeAsync(() =>
            {
                var channel = create(owner.Transport);
                var opened = new TaskCompletionSource<T>(
                    TaskCreationOptions.RunContinuationsAsynchronously
                );
                channel.OnAck += _ => opened.TrySetResult(channel);
                channel.OnClose += _ => opened.TrySetResult(channel);
                if (!started)
                {
                    owner.Start();
                    started = true;
                }
                return opened.Task;
            })
            .Unwrap();

    internal async Task WaitForPendingOpenAsync()
    {
        Assert.Equal("pending", await output.ReadLineAsync(TestContext.Current.CancellationToken));
    }

    internal Task<T> InvokeAsync<T>(Func<T> operation) => InvokeAsync(hub, operation);

    private static Task<T> InvokeAsync<T>(Hub hub, Func<T> operation)
    {
        var result = new TaskCompletionSource<T>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        Assert.True(
            hub.Post(() =>
            {
                try
                {
                    result.SetResult(operation());
                }
                catch (Exception error)
                {
                    result.SetException(error);
                }
            })
        );
        return result.Task;
    }
}
