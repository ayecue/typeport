using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Vault.Provider;
using static Typeport.Duplex.Tests.ProviderSetup;

namespace Typeport.Duplex.Tests;

public class SecurityRoutingTests : SecurityRoutingSetup
{
    [Theory]
    [InlineData(null)]
    [InlineData(SecurityLevel.Encryption)]
    public void should_close_an_insecure_channel_without_reading_an_early_open(SecurityLevel? level)
    {
        var peer = CreateTransport(level);
        var sibling = CreateChannel(peer, []);
        hub.RunReadyWork();
        var keeper = CreateKeeper(peer);

        peer.Receive(FixtureSetup.CreateOpenBatch(Vault.Definition));
        peer.Receive(FixtureSetup.CreateOpenBatch());
        Assert.Null(keeper.Connection);
        Assert.Empty(events);
        hub.RunReadyWork();

        Assert.Equal(["close:Insecure"], events);
        Assert.Equal(ErrorCode.Insecure, keeper.CloseReason);
        Assert.NotNull(sibling.Connection);
        Assert.Null(sibling.CloseReason);
        Assert.Equal(1, driver.IdentityCount);
        peer.Receive(FixtureSetup.CreateOpenBatch(Vault.Definition));
        hub.RunReadyWork();
        Assert.Equal(["close:Insecure"], events);
        Assert.Equal(1, driver.IdentityCount);
    }

    [Theory]
    [InlineData(null)]
    [InlineData(SecurityLevel.Authentication)]
    public void should_check_security_before_a_synchronous_open_during_startup(SecurityLevel? level)
    {
        var peer = CreateTransport(level);
        var sibling = CreateChannel(peer, []);
        var keeper = CreateKeeper(peer);
        driver.OnSend = () => peer.Receive(FixtureSetup.CreateOpenBatch(Vault.Definition));

        hub.RunReadyWork();

        Assert.Null(sibling.CloseReason);
        if (level == null)
        {
            Assert.Null(keeper.Connection);
            Assert.Equal(["close:Insecure"], events);
        }
        else
        {
            Assert.NotNull(keeper.Connection);
            Assert.Equal(["ack"], events);
        }
    }

    [Fact]
    public void should_accept_an_early_open_on_a_matching_transport()
    {
        var peer = CreateTransport(SecurityLevel.Authentication);
        hub.RunReadyWork();
        var keeper = CreateKeeper(peer);

        peer.Receive(FixtureSetup.CreateOpenBatch(Vault.Definition));
        Assert.NotNull(keeper.Connection);
        hub.RunReadyWork();

        Assert.Equal(["ack"], events);
        Assert.Null(keeper.CloseReason);
        Assert.Equal(1, driver.IdentityCount);
    }

    [Fact]
    public void should_release_the_key_if_the_security_check_throws()
    {
        var security = new RecordSecurity(level: SecurityLevel.Authentication);
        var peer = new Transport(hub, driver, security);
        var sibling = CreateChannel(peer, []);
        security.OnLevel = () => throw new ApplicationException();

        Assert.Throws<ApplicationException>(() => CreateKeeper(peer));
        var keeper = CreateKeeper(peer);
        peer.Receive(FixtureSetup.CreateOpenBatch(Vault.Definition));
        hub.RunReadyWork();

        Assert.NotNull(keeper.Connection);
        Assert.Null(sibling.CloseReason);
    }

    [Fact]
    public void should_report_shutdown_only_for_a_completed_attachment()
    {
        var security = new RecordSecurity(level: SecurityLevel.Authentication);
        var peer = new Transport(hub, driver, security);
        peer.OnShutdown += () => events.Add("shutdown");
        security.OnLevel = () => throw new ApplicationException();
        Assert.Throws<ApplicationException>(() => CreateKeeper(peer));
        hub.RunReadyWork();
        Assert.Empty(events);

        var keeper = CreateKeeper(peer);
        keeper.Close();
        hub.RunReadyWork();
        Assert.Equal(["close:ClosedChannel", "shutdown"], events);
    }

    [Fact]
    public void should_cancel_registration_if_the_hub_stops_during_the_security_check()
    {
        var security = new RecordSecurity(level: SecurityLevel.Authentication);
        var peer = new Transport(hub, driver, security);
        security.OnLevel = hub.Stop;
        Assert.Throws<InvalidOperationException>(() => CreateKeeper(peer));
        Assert.True(peer.Endpoints.IsEmpty);
        hub.RunReadyWork();
        Assert.Empty(driver.SentBatches);
    }

    [Theory]
    [InlineData(SecurityLevel.Authentication, ErrorCode.ConnectionLoss)]
    [InlineData(null, ErrorCode.Insecure)]
    public void should_check_security_before_reporting_an_earlier_disconnect(
        SecurityLevel? level,
        ErrorCode expected
    )
    {
        var peer = CreateTransport(level);
        peer.Disconnect();

        var keeper = CreateKeeper(peer);
        Assert.Null(keeper.CloseReason);
        Assert.Empty(events);
        Assert.Null(peer.Endpoints.Find(Vault.Definition.ChannelId, Role.Provider));
        Assert.Throws<InvalidOperationException>(() => CreateKeeper(peer));

        hub.RunReadyWork();
        Assert.Equal([$"close:{expected}"], events);
        Assert.Equal(expected, keeper.CloseReason);
        Assert.Empty(driver.SentBatches);
        Assert.True(peer.Endpoints.IsEmpty);
        Assert.Equal(
            ChannelExceptionKind.Unavailable,
            Assert.Throws<ChannelException>(() => keeper.GetSession()).Kind
        );
    }

    [Theory]
    [InlineData(ErrorCode.ConnectionLoss)]
    [InlineData(ErrorCode.Overload)]
    public void should_report_a_close_during_the_security_check_after_attachment(ErrorCode reason)
    {
        var security = new RecordSecurity(level: SecurityLevel.Authentication);
        var peer = new Transport(hub, driver, security);
        security.OnLevel =
            reason == ErrorCode.ConnectionLoss ? peer.Disconnect : () => peer.CloseAll(reason);

        var keeper = CreateKeeper(peer);

        Assert.Equal(reason, keeper.CloseReason);
        Assert.Null(peer.Endpoints.Find(Vault.Definition.ChannelId, Role.Provider));
        keeper.Close();
        hub.RunReadyWork();
        Assert.Equal([$"close:{reason}"], events);
        Assert.True(peer.Endpoints.IsEmpty);
        Assert.Empty(driver.SentBatches);
    }

    [Fact]
    public void should_reserve_the_key_of_an_insecure_channel_until_it_closes()
    {
        var peer = CreateTransport(null);
        CreateKeeper(peer);

        Assert.Null(peer.Endpoints.Find(Vault.Definition.ChannelId, Role.Provider));
        Assert.Throws<InvalidOperationException>(() => CreateKeeper(peer));
        hub.RunReadyWork();
        CreateKeeper(peer);
        hub.RunReadyWork();

        Assert.Equal(["close:Insecure", "close:Insecure"], events);
    }
}
