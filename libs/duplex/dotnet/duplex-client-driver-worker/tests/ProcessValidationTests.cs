using System.ComponentModel;
using System.Diagnostics;
using System.Text;
using Typeport.Duplex.Client.Driver.Worker.Tests.Support;
using Typeport.Duplex.IO.Worker;
using static Typeport.Duplex.Client.Driver.Worker.Tests.Support.ProcessSetup;

namespace Typeport.Duplex.Client.Driver.Worker.Tests;

public sealed class ProcessValidationTests
{
    [Fact]
    public void should_throw_argument_null_exception_for_null_start_info()
    {
        var error = Assert.Throws<ArgumentNullException>(() =>
            ClientWorkerDriver.PrepareProcess(new Hub(), null!)
        );

        Assert.Equal("startInfo", error.ParamName);
    }

    [Fact]
    public void should_reject_shell_execution_before_launch()
    {
        var info = CreatePipeInfo();
        info.UseShellExecute = true;

        AssertPipesInvalid(info);
    }

    [Theory]
    [InlineData(false, true, false)]
    [InlineData(true, false, false)]
    [InlineData(true, true, true)]
    public void should_reject_non_binary_pipe_flags_before_launch(
        bool redirectInput,
        bool redirectOutput,
        bool redirectError
    )
    {
        var info = CreatePipeInfo();
        info.RedirectStandardInput = redirectInput;
        info.RedirectStandardOutput = redirectOutput;
        info.RedirectStandardError = redirectError;

        AssertPipesInvalid(info);
    }

    [Fact]
    public void should_reject_standard_input_encoding_before_launch()
    {
        var info = CreatePipeInfo();
        info.StandardInputEncoding = Encoding.UTF8;

        AssertPipesInvalid(info);
    }

    [Fact]
    public void should_reject_stopped_hub_before_starting_process()
    {
        var info = CreatePipeInfo();
        var stoppedHub = new Hub();
        stoppedHub.Stop();

        var error = Assert.Throws<InvalidOperationException>(() =>
            ClientWorkerDriver.PrepareProcess(stoppedHub, info)
        );

        Assert.Equal("Prepare on the active hub owner.", error.Message);
    }

    [Fact]
    public void should_reject_duplicate_additional_role_before_starting_process()
    {
        var info = CreatePipeInfo();

        var error = Assert.Throws<ArgumentException>(() =>
            ClientWorkerDriver.PrepareProcess(
                new Hub(),
                info,
                additional: new WorkerAttachment(DriverRoles.Client)
            )
        );

        Assert.Equal("additional", error.ParamName);
    }

    [Fact]
    public void should_attempt_process_start_after_passing_validation()
    {
        ProcessStartInfo info = CreatePipeInfo();

        Assert.Throws<Win32Exception>(() =>
            ClientWorkerDriver.PrepareProcess(
                new Hub(),
                info,
                additional: new WorkerAttachment(DriverRoles.Provider)
            )
        );
    }

    [Fact]
    public void should_validate_standard_io_owner_before_opening_console_streams()
    {
        Assert.Throws<ArgumentNullException>(() => ClientWorkerDriver.PrepareStdio(null!));

        var stoppedHub = new Hub();
        stoppedHub.Stop();
        Assert.Throws<InvalidOperationException>(() => ClientWorkerDriver.PrepareStdio(stoppedHub));

        var duplicate = Assert.Throws<ArgumentException>(() =>
            ClientWorkerDriver.PrepareStdio(new Hub(), additional: ClientWorkerDriver.Attachment)
        );
        Assert.Equal("additional", duplicate.ParamName);
    }
}
