namespace Typeport.Duplex.Provider.Driver.Stream.Tests;

public class AdoptionTests
{
    [Fact]
    public void should_adopt_streams_as_provider()
    {
        using var stream = ProviderStreamDriver.CreateFromStream(new MemoryStream());
        using var tcp = ProviderStreamDriver.CreateFromStream(new MemoryStream(), "tcp");
        using var stdio = ProviderStreamDriver.CreateFromStdio(
            new MemoryStream(),
            new MemoryStream()
        );

        Assert.Equal(("stream", DriverRoles.Provider), (stream.Name, stream.Roles));
        Assert.Equal(("tcp", DriverRoles.Provider), (tcp.Name, tcp.Roles));
        Assert.Equal(("stdio", DriverRoles.Provider), (stdio.Name, stdio.Roles));
    }
}
