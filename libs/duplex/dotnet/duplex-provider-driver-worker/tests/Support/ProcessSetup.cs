using System.Diagnostics;
using Typeport.Duplex.Worker.Child;

namespace Typeport.Duplex.Provider.Driver.Worker.Tests;

internal static class ProcessSetup
{
    internal static ProcessStartInfo CreateChild(string role) =>
        new(Environment.GetEnvironmentVariable("DOTNET_HOST_PATH") ?? "dotnet")
        {
            ArgumentList = { typeof(Program).Assembly.Location, role },
            UseShellExecute = false,
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
        };

    internal static void RunUntil(Hub hub, Func<bool> finished) =>
        Assert.True(
            SpinWait.SpinUntil(
                () =>
                {
                    hub.RunReadyWork();
                    return finished();
                },
                TimeSpan.FromSeconds(10)
            )
        );
}
