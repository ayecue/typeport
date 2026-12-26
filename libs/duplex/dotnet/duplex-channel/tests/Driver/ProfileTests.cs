using Typeport.Duplex.Internal.Channel;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Login.Provider;

namespace Typeport.Duplex.Tests.Driver;

using Client = Typeport.Duplex.TestSupport.Calculator.Client;

public class ProfileTests : ProfileSetup
{
    [Theory]
    [InlineData(DriverRoles.None, Capabilities.Persistent, WriteCompletion.Tracked)]
    [InlineData((DriverRoles)4, Capabilities.Persistent, WriteCompletion.Tracked)]
    [InlineData(DriverRoles.Provider, (Capabilities)2, WriteCompletion.Tracked)]
    [InlineData(DriverRoles.Client, Capabilities.None, (WriteCompletion)0)]
    public void should_release_a_driver_with_invalid_declarations(
        DriverRoles roles,
        Capabilities capabilities,
        WriteCompletion completion
    )
    {
        var driver = new StartupDriver
        {
            Roles = roles,
            Capabilities = capabilities,
            Completion = completion,
        };
        Assert.Throws<ArgumentException>(() => Transport.Prepare(hub, driver));
        Assert.Equal(0, driver.StartCount);
        Assert.Equal(1, driver.DisposeCount);
    }

    [Fact]
    public void should_keep_the_original_driver_declarations_for_later_channels()
    {
        var driver = new StartupDriver { Roles = DriverRoles.Provider };
        using var owner = Transport.Prepare(hub, driver);
        var transport = owner.Transport;
        driver.Roles = DriverRoles.Client;
        driver.Capabilities = Capabilities.None;
        driver.Completion = WriteCompletion.Tracked;
        driver.StreamWindow = 1;
        driver.Flavour = "other";

        Assert.Throws<InvalidOperationException>(() =>
            new Client.UserChannel(transport, new Client.UserRouter())
        );
        owner.Start();
        _ = new CalculatorChannel(transport, new CalculatorRouter());
        hub.RunReadyWork();

        Assert.Null(transport.EndReason);
        Assert.Single(driver.Records);
        Assert.Equal("memory", transport.Profile.Name);
        Assert.Equal(128u, transport.Profile.StreamWindow);
        Assert.Equal(WriteCompletion.Untracked, transport.Profile.Completion);
        Assert.Equal(1, transport.Endpoints.Count);
    }

    [Fact]
    public void should_require_persistence_only_for_protocols_that_declare_it()
    {
        var driver = new StartupDriver { Capabilities = Capabilities.None };
        using var owner = Transport.Prepare(hub, driver);
        driver.Capabilities = Capabilities.Persistent;
        Assert.Throws<InvalidOperationException>(() =>
            new CalculatorChannel(owner.Transport, new CalculatorRouter())
        );
        Assert.Throws<InvalidOperationException>(() =>
            new Client.UserChannel(owner.Transport, new Client.UserRouter())
        );
        _ = new ServiceChannel(owner.Transport, new ServiceRouter());
        owner.Start();
        hub.RunReadyWork();
        Assert.Single(driver.Records);
    }

    [Fact]
    public void should_resolve_the_window_from_options_flavour_and_driver_in_order()
    {
        using var owner = Transport.Prepare(hub, new HttpDriver());
        var options = new ChannelOptions();
        uint GetWindow(Flavour? flavour) =>
            new ChannelSettings(
                options,
                flavour,
                Role.Client,
                owner.Transport.Profile.StreamWindow,
                Calculation.Binding
            ).StreamWindow;

        Assert.Equal(4096u, GetWindow(null));
        var flavour = new Flavour("http", null, null, streamWindow: 12);
        Assert.Equal(12u, GetWindow(flavour));
        options.StreamWindow = 6;
        Assert.Equal(6u, GetWindow(flavour));
    }

    [Fact]
    public void should_expose_start_and_input_only_to_their_owners()
    {
        Assert.Empty(typeof(Transport).GetConstructors());
        Assert.Null(typeof(Transport).GetMethod("Start"));
        Assert.Null(typeof(Transport).GetMethod("Receive"));
        Assert.False(typeof(IDriverReceiver).IsAssignableFrom(typeof(Transport)));
        Assert.DoesNotContain(
            typeof(Transport).GetProperties(),
            property => typeof(IDriver).IsAssignableFrom(property.PropertyType)
        );
    }
}
