using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Login.Client;

namespace Typeport.Duplex.Tests;

public class RefusalTests : ClientSetup
{
    [Theory]
    [InlineData(new byte[] { 1 }, Denial.WrongToken)]
    [InlineData(new byte[] { 9 }, null)]
    [InlineData(new byte[] { 1, 0 }, null)]
    [InlineData(new byte[0], null)]
    public void should_close_when_denied_even_if_the_payload_is_malformed(
        byte[] payload,
        Denial? expected
    )
    {
        var channel = CreateMember();
        hub.RunReadyWork();
        driver.ReadFrames();

        Receive(
            Login.Definition,
            new Control(FrameKind.Refuse) { Reason = ErrorCode.Denial, Payload = payload }
        );
        hub.RunReadyWork();

        Assert.Equal(expected, channel.Denial);
        Assert.Equal(["close:Denial"], events);
        Assert.Null(channel.VersionRefusal);
        Assert.Empty(driver.ReadFrames());
    }

    [Fact]
    public void should_stop_a_blocked_open_when_refused()
    {
        var channel = CreateUser();
        driver.QueuedBytes = FullQueue;
        hub.RunReadyWork();

        Receive(Calculation.Definition, new Control(FrameKind.Refuse) { Reason = ErrorCode.Busy });
        driver.QueuedBytes = 0;
        now += RetryMilliseconds;
        hub.RunReadyWork();

        Assert.Equal(ErrorCode.Busy, channel.CloseReason);
        Assert.Empty(driver.SentBatches);
    }

    [Theory]
    [InlineData(
        ErrorCode.VersionMismatch,
        0,
        VersionConflict.OlderProvider,
        "The provider is at version 0.4 which does not satisfy the client requirement of 1.x. Please update the provider."
    )]
    [InlineData(
        ErrorCode.VersionMismatch,
        2,
        VersionConflict.NewerProvider,
        "The provider is at version 2.4 which does not satisfy the client requirement of 1.x. Please update the client."
    )]
    [InlineData(
        ErrorCode.VersionMismatch,
        1,
        VersionConflict.DefinitionDifference,
        "The provider at version 1.4 accepts the client's version 1.1 but their definitions of it differ; rebuild one of them."
    )]
    [InlineData(
        ErrorCode.UnsupportedVersion,
        1,
        VersionConflict.NewerProvider,
        "The provider is at version 1.4 which does not satisfy the client requirement of 1.1. Please update the client."
    )]
    public void should_tell_which_side_needs_an_update(
        ErrorCode reason,
        int major,
        VersionConflict conflict,
        string text
    )
    {
        var channel = CreateUser();
        hub.RunReadyWork();

        Receive(
            Calculation.Definition,
            new Control(FrameKind.Refuse)
            {
                Reason = reason,
                Core = new VersionNumber(1, 0),
                Protocol = new VersionNumber((ushort)major, 4),
                Majors = [(ushort)major],
            }
        );

        Assert.Equal(reason, channel.CloseReason);
        Assert.Equal(VersionSubject.Protocol, channel.VersionRefusal!.Subject);
        Assert.Equal(conflict, channel.VersionRefusal.Conflict);
        Assert.Equal(text, channel.VersionRefusal.ToString());
    }

    [Fact]
    public void should_compare_core_versions_if_their_majors_differ()
    {
        var channel = CreateUser();
        hub.RunReadyWork();

        Receive(
            Calculation.Definition,
            new Control(FrameKind.Refuse)
            {
                Reason = ErrorCode.VersionMismatch,
                Core = new VersionNumber(2, 0),
                Protocol = Calculation.Definition.Version,
                Majors = [1],
            }
        );

        Assert.Equal(VersionSubject.Core, channel.VersionRefusal!.Subject);
        Assert.Equal(VersionConflict.NewerProvider, channel.VersionRefusal.Conflict);
        Assert.StartsWith(
            "The provider's duplex core is at version 2.0",
            channel.VersionRefusal.ToString()
        );
    }
}
