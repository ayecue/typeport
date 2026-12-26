#nullable enable
using System;
using System.Diagnostics;
using Typeport.Duplex.Internal.IO.Worker;
using Typeport.Duplex.IO.Stream;

namespace Typeport.Duplex.IO.Worker;

public sealed partial class WorkerAttachment
{
    /// <summary>Starts a child whose lifetime ends when the driver closes its pipes.</summary>
    public PreparedTransport PrepareProcess(
        Hub hub,
        ProcessStartInfo startInfo,
        TransportOptions? options = null,
        ITransportSecurity? security = null,
        WorkerAttachment? additional = null
    )
    {
        ArgumentNullException.ThrowIfNull(startInfo);
        if (
            startInfo.UseShellExecute
            || !startInfo.RedirectStandardInput
            || !startInfo.RedirectStandardOutput
            || startInfo.RedirectStandardError
            || startInfo.StandardInputEncoding != null
        )
            throw new ArgumentException(
                "Redirect only binary stdin and stdout and disable shell execution.",
                nameof(startInfo)
            );
        var roles = ValidateOwner(hub, additional);
        var child =
            Process.Start(startInfo)
            ?? throw new InvalidOperationException("The child process did not start.");
        return CreateDriver(new ChildOutput(child), () => child.StandardInput.BaseStream, roles)
            .Prepare(hub, options, security);
    }

    /// <summary>Reserves this process's stdin and stdout for binary records.</summary>
    public PreparedTransport PrepareStandardIO(
        Hub hub,
        TransportOptions? options = null,
        ITransportSecurity? security = null,
        WorkerAttachment? additional = null
    )
    {
        var roles = ValidateOwner(hub, additional);
        return CreateDriver(Console.OpenStandardInput(), Console.OpenStandardOutput, roles)
            .Prepare(hub, options, security);
    }

    private static StreamDriver CreateDriver(
        System.IO.Stream input,
        Func<System.IO.Stream> openOutput,
        DriverRoles roles
    )
    {
        try
        {
            return StreamDriver.CreateFromStdio(input, openOutput(), roles);
        }
        catch
        {
            input.Dispose();
            throw;
        }
    }

    private DriverRoles ValidateOwner(Hub hub, WorkerAttachment? additional)
    {
        ArgumentNullException.ThrowIfNull(hub);
        if (!hub.IsCurrent || hub.StopToken.IsCancellationRequested)
            throw new InvalidOperationException("Prepare on the active hub owner.");
        return Combine(additional);
    }
}
