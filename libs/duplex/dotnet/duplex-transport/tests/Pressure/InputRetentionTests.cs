using System.Buffers;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Network;
using Typeport.Duplex.TestSupport;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Tests.Pressure;

public class InputRetentionTests
{
    [Theory]
    [InlineData(1, 8)]
    [InlineData(2, 32)]
    [InlineData(3, 128)]
    public void should_match_a_recount_of_the_queue(int seed, int maxCount)
    {
        var fixture = new RetentionSetup();
        var random = new Random(seed);
        var records = RetentionSetup.CreateRecords(random);
        var exactCount = 0;
        for (var step = 0; step < 3_000; step++)
        {
            var isGrowing = step / maxCount % 2 == 0;
            if (random.Next(4) < (isGrowing ? 3 : 1) && fixture.frames.Count < maxCount)
            {
                if (random.Next(20) == 0)
                    records[random.Next(records.Length)] = new byte[random.Next(1, 200_000)];
                fixture.Enqueue(random, records[random.Next(records.Length)]);
            }
            else if (fixture.frames.Count > 0)
                fixture.Dequeue();
            if (random.Next(8) == 0)
                fixture.VerifyCompaction();
            if (random.Next(3) == 0 && fixture.VerifyBytes())
                exactCount++;
            if (random.Next(500) == 0)
            {
                fixture.retention.Clear();
                fixture.frames.Clear();
            }
        }
        while (fixture.frames.Count > 0)
            fixture.Dequeue();
        Assert.Equal(0, fixture.retention.Bytes);
        Assert.True(exactCount > 100);
    }

    [Theory]
    [InlineData(RetentionSetup.MaxSharedBytes - 2)]
    [InlineData(RetentionSetup.MaxSharedBytes - 1)]
    [InlineData(RetentionSetup.MaxSharedBytes)]
    public void should_count_alternating_records_once_at_the_limit(int length)
    {
        var fixture = new RetentionSetup();
        var first = new byte[length - 1];
        var second = new byte[1];
        for (var index = 0; index < 4; index++)
        {
            fixture.Enqueue(first, 0, first.Length / 4);
            fixture.Enqueue(second, 0, 1);
        }
        Assert.Equal(length, fixture.retention.Bytes);
        fixture.Dequeue();
        Assert.Equal(length, fixture.retention.Bytes);
    }

    [Fact]
    public void should_retain_the_charge_until_the_last_message_of_a_record_is_dequeued()
    {
        var fixture = new RetentionSetup();
        var record = new byte[RetentionSetup.MaxSharedBytes];
        fixture.Enqueue(record, 0, 1);
        Assert.Equal(RetentionSetup.MaxSharedBytes, fixture.retention.Bytes);
        fixture.Enqueue(record, 1, 2);
        fixture.Dequeue();
        Assert.Equal(RetentionSetup.MaxSharedBytes, fixture.retention.Bytes);
    }

    [Fact]
    public void should_charge_the_backing_array_length_of_a_pooled_buffer()
    {
        var retention = new InputRetention();
        var driver = new ControlledDriver();
        var pressure = new ReadPressure(driver);
        var rented = ArrayPool<byte>.Shared.Rent(1_114_112);
        var lease = new PooledBuffer(ArrayPool<byte>.Shared, rented, 578_136);
        try
        {
            var frame = new Frame(FrameKind.Message)
            {
                Body = new BinaryReader(rented, 0, 578_136),
            };
            retention.Enqueue(new DispatchEntry(() => { }, frame, lease: lease));
            Assert.Equal(rented.Length, retention.Bytes);
            pressure.HandleBytes(retention.Bytes);
            Assert.True(pressure.IsPaused);
            Assert.Equal(["pause"], driver.Events);
            var dequeued = retention.Dequeue();
            dequeued.ReleaseLease();
            Assert.Equal(0, retention.Bytes);
        }
        finally
        {
            lease.Release();
        }
    }
}
