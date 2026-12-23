using System.Collections.Concurrent;
using System.Diagnostics;
using System.Net;
using Typeport.Duplex.Driver.Stream.Tests.Support;
using Typeport.Duplex.Security;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator;
using static Typeport.Duplex.Driver.Stream.Tests.Support.RustClientSetup;

namespace Typeport.Duplex.Driver.Stream.Tests;

public class RustClientTests
{
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task Should_serve_the_rust_core_over_tcp(bool isSecure)
    {
        var security = isSecure
            ? new NoiseSecurity(
                SecurityRole.Responder,
                ProviderIdentity,
                NoiseSecurity.CreatePinnedKeyVerifier(NoiseSecurity.DerivePublicKey(UserIdentity)),
                signsBatches: true
            )
            : null;
        var hub = new Hub();
        hub.Start();
        var logTexts = new BlockingCollection<string>();
        var closeReasons = new BlockingCollection<ErrorCode>();
        using var provider = new TcpProvider(
            hub,
            new IPEndPoint(IPAddress.Loopback, 0),
            driver =>
            {
                CalculatorChannel? channel = null;
                channel = new CalculatorChannel(
                    driver.Transport,
                    new Responder(hub, logTexts, () => channel!),
                    new ChannelOptions()
                );
                channel.OnClose += closeReasons.Add;
            },
            security
        );
        provider.Start();
        var start = new ProcessStartInfo(
            "cargo",
            [
                "run",
                "--quiet",
                "-p",
                "duplex-driver-stream",
                "--features",
                "security",
                "--example",
                "tcp-user",
                "--",
                provider.Endpoint.Port.ToString(),
                isSecure ? "secure" : "clear",
            ]
        )
        {
            WorkingDirectory = Path.Combine(Scenario.Duplex, "rs"),
            RedirectStandardOutput = true,
            RedirectStandardError = true,
        };

        using var user = Process.Start(start)!;
        var cancellation = TestContext.Current.CancellationToken;
        var output = user.StandardOutput.ReadToEndAsync(cancellation);
        var errors = user.StandardError.ReadToEndAsync(cancellation);
        var processCompletion = user.WaitForExit(WaitLimit);
        if (!processCompletion)
        {
            user.Kill();
        }
        var reason = closeReasons.TryTake(out var code, TimeSpan.FromSeconds(10))
            ? code
            : (ErrorCode?)null;
        hub.Stop();

        Assert.True(processCompletion && user.ExitCode == 0, await errors);
        Assert.Equal(
            ["Active", "ClosedChannel"],
            (await output).Split('\n', StringSplitOptions.RemoveEmptyEntries)
        );
        Assert.Equal(["from rust"], logTexts);
        Assert.Equal(ErrorCode.ClosedChannel, reason);
    }
}
