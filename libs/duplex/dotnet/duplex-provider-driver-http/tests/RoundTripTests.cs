using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Hosting;
using Microsoft.Extensions.Logging;
using Typeport.Duplex.Client.Driver.Http;
using Typeport.Duplex.IO.Http;
using Typeport.Duplex.Provider.Driver.Http;
using Typeport.Duplex.Tests.Support;
using Service = Typeport.Duplex.TestSupport.Calculator.Provider;
using User = Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Tests;

public sealed class RoundTripTests
{
    [Theory]
    [InlineData("http")]
    [InlineData("http_stream")]
    [InlineData("sse")]
    public async Task should_support_reverse_requests_over_kestrel(string flavour)
    {
        var token = TestContext.Current.CancellationToken;
        var mode =
            flavour == "http" ? HttpMode.LongPoll
            : flavour == "sse" ? HttpMode.Events
            : HttpMode.Stream;
        var hub = new Hub();
        hub.Start();
        using var provider = new HttpProvider(
            hub,
            new(mode, 4, 8),
            transport =>
            {
                Assert.True(hub.IsCurrent);
                var router = new Calculator();
                router.Channel = new Service.CalculatorChannel(transport, router);
            }
        );
        var builder = WebApplication.CreateSlimBuilder();
        builder.WebHost.UseUrls("http://127.0.0.1:0");
        builder.Logging.ClearProviders();
        await using var app = builder.Build();
        app.Run(provider.HandleAsync);
        PreparedTransport? owner = null;
        try
        {
            await app.StartAsync(token);
            var url = new Uri(app.Urls.Single() + "/duplex");
            var ready = new TaskCompletionSource<Task<long>>(
                TaskCreationOptions.RunContinuationsAsynchronously
            );
            hub.Post(() =>
            {
                var driver = new HttpDriver(new(url, mode));
                owner = Transport.Prepare(hub, driver);
                var user = new User.UserChannel(owner.Transport, new Confirmation());
                owner.Start();
                ready.SetResult(user.AddAsync(new User.Add(40, 2), token));
            });
            Assert.Equal(42, await ready.Task.Unwrap().WaitAsync(TimeSpan.FromSeconds(10), token));
        }
        finally
        {
            provider.Dispose();
            await hub.StopAsync(() => owner?.Dispose());
            await app.StopAsync(token);
        }
    }
}
