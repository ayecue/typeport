using System.Diagnostics;

namespace Typeport.Duplex.Provider.Driver.Worker.Tests;

internal sealed class IdleChild : IDisposable
{
    private readonly string path = Path.Combine(AppContext.BaseDirectory, Path.GetRandomFileName());
    private Process? child;

    internal IdleChild(ProcessStartInfo startInfo)
    {
        StartInfo = startInfo;
        StartInfo.ArgumentList.Add(path);
    }

    internal ProcessStartInfo StartInfo { get; }

    internal void Capture()
    {
        Assert.True(SpinWait.SpinUntil(() => File.Exists(path), TimeSpan.FromSeconds(5)));
        child = Process.GetProcessById(int.Parse(File.ReadAllText(path)));
    }

    internal Task WaitForExitAsync()
    {
        Assert.NotNull(child);
        var token = TestContext.Current.CancellationToken;
        return child.WaitForExitAsync(token).WaitAsync(TimeSpan.FromSeconds(5), token);
    }

    public void Dispose()
    {
        child?.Dispose();
        File.Delete(path);
        File.Delete(path + ".tmp");
    }
}
