using System.Diagnostics;

namespace Typeport.Duplex.Client.Driver.Worker.Tests.Support;

internal static class ProcessSetup
{
    internal static ProcessStartInfo CreatePipeInfo() =>
        new("typeport-missing-worker-executable-for-validation-tests")
        {
            UseShellExecute = false,
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
            RedirectStandardError = false,
        };

    internal static void AssertPipesInvalid(ProcessStartInfo info)
    {
        var error = Assert.Throws<ArgumentException>(() =>
            ClientWorkerDriver.PrepareProcess(new Hub(), info)
        );

        Assert.Equal("startInfo", error.ParamName);
        Assert.StartsWith(
            "Redirect only binary stdin and stdout and disable shell execution.",
            error.Message
        );
    }
}
