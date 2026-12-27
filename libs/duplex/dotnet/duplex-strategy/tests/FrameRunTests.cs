namespace Typeport.Duplex.Strategy.Tests;

public sealed class FrameRunTests
{
    [Fact]
    public void should_assign_route_and_offsets_on_construction()
    {
        var route = new object();
        var run = new FrameRun<object>(route, 512, 480);

        Assert.Same(route, run.Route);
        Assert.Equal(512, run.End);
        Assert.Equal(480, run.LastFrameStart);
    }

    [Fact]
    public void should_mutate_end_and_last_frame_start_independently()
    {
        var route = "tcp";
        var run = new FrameRun<string>(route, 100, 0);

        run.End = 250;
        Assert.Equal(250, run.End);
        Assert.Equal(0, run.LastFrameStart);

        run.LastFrameStart = 230;
        Assert.Equal(250, run.End);
        Assert.Equal(230, run.LastFrameStart);
        Assert.Equal("tcp", run.Route);
    }

    [Theory]
    [InlineData(0, 0)]
    [InlineData(int.MaxValue, int.MaxValue)]
    [InlineData(int.MaxValue, 0)]
    public void should_accept_offset_boundaries(int end, int lastFrameStart)
    {
        var run = new FrameRun<int>(0, end, lastFrameStart);

        run.End = int.MaxValue - end;
        run.LastFrameStart = lastFrameStart;

        Assert.Equal(int.MaxValue - end, run.End);
        Assert.Equal(lastFrameStart, run.LastFrameStart);
    }

    [Fact]
    public void should_not_share_mutable_offsets_between_instances()
    {
        var route = new object();
        var first = new FrameRun<object>(route, 100, 10);
        var second = new FrameRun<object>(route, 100, 10);

        first.End = 400;
        first.LastFrameStart = 350;

        Assert.NotSame(first, second);
        Assert.Same(route, second.Route);
        Assert.Equal(100, second.End);
        Assert.Equal(10, second.LastFrameStart);
    }
}
