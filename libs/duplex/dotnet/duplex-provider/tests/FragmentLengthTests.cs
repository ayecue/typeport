using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.TestSupport.FragmentSetup;

namespace Typeport.Duplex.Tests;

public class FragmentLengthTests
{
    [Theory]
    [InlineData(FrameKind.Message, Connection)]
    [InlineData(FrameKind.Ping, Connection)]
    [InlineData(FrameKind.Open, 0u)]
    public void should_allocate_for_the_first_fragment_instead_of_the_declared_length(
        FrameKind kind,
        uint connection
    )
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        provider.Open();
        var frame = DeclaredFrame.Encode((uint)kind, DeclaredFrame.FrameLength, 0, 0);
        var fragment = EncodeFragment(frame, 0, frame.Length - 1, connection);

        var start = GC.GetAllocatedBytesForCurrentThread();
        provider.Transport.Receive(fragment);
        var allocated = GC.GetAllocatedBytesForCurrentThread() - start;

        Assert.InRange(allocated, 0, DeclaredFrame.MaxFirstFragmentAllocation);
    }

    [Fact]
    public void should_reject_a_request_whose_length_exceeds_an_array()
    {
        const byte RequestId = 5;
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        provider.Open();
        provider.Driver.ReadFrames();
        var frame = DeclaredFrame.Encode((uint)FrameKind.Message, int.MaxValue, 1, RequestId, 0);

        provider.Receive(EncodeFragment(frame, 0, frame.Length - 1));
        provider.Receive(EncodeFragment(frame, frame.Length - 1, frame.Length));

        Assert.Equal([$"Failure(id {RequestId}, Overload, )"], provider.Driver.ReadFrames());
        Assert.Null(provider.Channel.CloseReason);
    }

    [Theory]
    [InlineData(FrameKind.Open, 0u)]
    [InlineData(FrameKind.Ping, Connection)]
    public void should_discard_a_short_control_whose_length_exceeds_an_array(
        FrameKind kind,
        uint connection
    )
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        provider.Open();
        var names = new List<string>();
        provider.Router.OnLog = () => names.Add("log");
        var frame = DeclaredFrame.Encode((uint)kind, int.MaxValue, 0, 0);

        provider.Receive(EncodeFragment(frame, 0, frame.Length - 1, connection));
        provider.Receive(EncodeFragment(frame, frame.Length - 1, frame.Length, connection));

        Assert.Equal(1, provider.ReadTransport().Counters.MalformedSlices);
        provider.Receive(ProviderSetup.EncodeLog());
        Assert.Equal(["log"], names);
    }

    [Fact]
    public void should_accept_an_open_in_single_byte_fragments_after_a_malformed_one()
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        var malformed = DeclaredFrame.Encode((uint)FrameKind.Open, int.MaxValue, 0);
        provider.Receive(EncodeFragment(malformed, 0, malformed.Length, 0));
        var open = EncodeFrame(encoder => encoder.WriteControl(CreateOpen(Calculation.Definition)));

        provider.Receive(EncodeFragment(open, 0, FirstFragmentLength, 0));
        for (var start = FirstFragmentLength; start < open.Length; start++)
        {
            provider.Receive(EncodeFragment(open, start, start + 1, 0));
        }

        Assert.NotNull(provider.Channel.Connection);
    }

    [Theory]
    [InlineData((uint)FrameKind.Message)]
    [InlineData((uint)FrameKind.Ping)]
    [InlineData((uint)FrameKind.Fragment)]
    [InlineData(DeclaredFrame.UnknownKind)]
    public void should_discard_a_slice_whose_frame_length_exceeds_an_array(uint kind)
    {
        var provider = new MonitoredProvider(MonitoredProvider.Metrics);
        provider.Open();
        provider.Driver.ReadFrames();
        var frame = DeclaredFrame.Encode(kind, int.MaxValue, 0);

        provider.Receive(DeclaredFrame.EncodeBeforePing(frame, Connection));

        Assert.Equal(1, provider.ReadTransport().Counters.MalformedSlices);
        Assert.Empty(provider.Driver.ReadFrames());
        Assert.Null(provider.Channel.CloseReason);
    }
}
