namespace Typeport.Duplex.Strategy.Tests;

public class LimitTests
{
    [Theory]
    [InlineData(0, 100, 50)]
    [InlineData(3, 100, 0)]
    [InlineData(3, 100, 101)]
    [InlineData(3, DeliveryLimits.MaxBufferedBytes, 50)]
    public void should_reject_invalid_limits(int keys, int bytes, int updateBytes)
    {
        var limits = new SnapshotLimits(keys, bytes, updateBytes);
        var snapshots = new SnapshotStrategy(SnapshotFixture.Limits);

        Assert.Throws<ArgumentOutOfRangeException>("limits", () => new SnapshotStrategy(limits));
        Assert.Throws<ArgumentOutOfRangeException>(
            "options",
            () => snapshots.Bind(new object(), new SnapshotOptions(limits, 100))
        );
    }

    [Theory]
    [InlineData(4, 100, 50, 100, null)]
    [InlineData(3, 101, 50, 100, null)]
    [InlineData(3, 100, 51, 100, null)]
    [InlineData(3, 100, 50, 0, null)]
    [InlineData(3, 100, 50, 100, 0)]
    public void should_reject_options_beyond_the_limits_of_the_transport(
        int keys,
        int bytes,
        int updateBytes,
        int maxAge,
        int? interval
    )
    {
        var snapshots = new SnapshotStrategy(SnapshotFixture.Limits);
        var limits = new SnapshotLimits(keys, bytes, updateBytes);

        Assert.Throws<ArgumentOutOfRangeException>(
            "options",
            () => snapshots.Bind(new object(), new SnapshotOptions(limits, maxAge, interval))
        );
    }

    [Fact]
    public void should_bind_an_id_once()
    {
        var snapshots = new SnapshotStrategy(SnapshotFixture.Limits);
        var binding = new object();

        Assert.Equal(50, snapshots.Bind(binding, SnapshotFixture.Manual));
        Assert.Throws<ArgumentException>(() => snapshots.Bind(binding, SnapshotFixture.Manual));
    }
}
