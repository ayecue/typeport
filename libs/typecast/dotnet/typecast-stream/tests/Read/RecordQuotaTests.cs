using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Stream.Read;
using Typeport.Typecast.Stream.Tests.Support;
using static Typeport.Typecast.Stream.Tests.Support.RecordStreamFixture;

namespace Typeport.Typecast.Stream.Tests.Read;

public class RecordQuotaTests
{
    [Fact]
    public void should_keep_a_refused_record_for_the_next_call()
    {
        var stream = new RecordStream(LengthEnvelope.Instance);
        var input = EncloseAll([1], [2, 3], [4]);
        var records = new List<byte[]>();
        var smallQuota = new RecordingQuota(maxLength: 1);

        Assert.False(stream.Process(input, input.Length, records.Add, smallQuota));
        Assert.Equal([1], Assert.Single(records));
        Assert.Equal([1], smallQuota.Reserved);
        Assert.Empty(smallQuota.Released);
        Assert.Equal(5, stream.UnreadBytes);

        Assert.True(stream.Process([], 0, records.Add, new RecordingQuota()));
        Assert.Equal(
            [
                [1],
                [2, 3],
                [4],
            ],
            records
        );
        Assert.Equal(0, stream.UnreadBytes);
    }

    [Fact]
    public void should_release_only_the_record_whose_receiver_throws()
    {
        var stream = new RecordStream(LengthEnvelope.Instance);
        var input = EncloseAll([1], [2, 3], [4, 5, 6]);
        var quota = new RecordingQuota();
        var error = new InvalidOperationException();
        var records = new List<byte[]>();
        void Receive(byte[] record)
        {
            if (record.Length == 2)
                throw error;
            records.Add(record);
        }

        var thrownError = Record.Exception(() =>
            stream.Process(input, input.Length, Receive, quota)
        );

        Assert.Same(error, thrownError);
        Assert.Equal([1, 2], quota.Reserved);
        Assert.Equal([2], quota.Released);
        Assert.True(stream.Process([], 0, Receive, quota));
        Assert.Equal(
            [
                [1],
                [4, 5, 6],
            ],
            records
        );
        Assert.Equal([2], quota.Released);
    }

    [Fact]
    public void should_release_a_record_that_cannot_be_allocated()
    {
        var stream = new RecordStream(new UnallocatableEnvelope(), int.MaxValue);
        var quota = new RecordingQuota();

        Assert.Throws<OutOfMemoryException>(() =>
            stream.Process([1], 1, _ => Assert.Fail("received"), quota)
        );

        Assert.Equal([int.MaxValue], quota.Reserved);
        Assert.Equal([int.MaxValue], quota.Released);
    }
}
