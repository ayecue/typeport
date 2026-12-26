namespace Typeport.Duplex.Tests.Pressure;

public class RetentionTests : RetentionSetup
{
    [Fact]
    public void should_dispatch_a_large_record_inline_without_pausing()
    {
        transport.Receive(EncodeLargeLogs(PauseAboveBytes + 1));
        Assert.NotEmpty(handlers.Events);
        Assert.Empty(driver.Events);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_count_a_shared_record_once_across_intervening_work(bool withBody)
    {
        var record = EncodeLargeLogs(PauseAboveBytes / 2 + 1);
        handlers.OnAdd = _ =>
        {
            transport.Receive(record);
            if (withBody)
                Enqueue(new byte[1], 0, 1);
            else
                transport.Order.Enqueue(() => { });
            transport.Receive(record);
            return new ValueTask<long>(5);
        };
        transport.Receive(EncodeRequest(0, 0));
        hub.RunReadyWork();
        Assert.True(handlers.Events.Count > 1);
        Assert.Empty(driver.Events);
    }

    [Theory]
    [InlineData(MaxSharedBytes, true)]
    [InlineData(MaxSharedBytes - 1, false)]
    public void should_update_read_pressure_on_release_and_after_the_last_reference(
        int remaining,
        bool paused
    )
    {
        var mark = transport.Order.Reserve();
        var record = new byte[PauseAboveBytes + 1 - remaining];
        var half = record.Length / 2;
        Enqueue(record, 0, half);
        transport.Order.Enqueue(() => { });
        Enqueue(record, half, record.Length);
        Enqueue(new byte[remaining], 0, remaining);
        Assert.Empty(driver.Events);
        transport.Order.Release(mark);
        Assert.Equal(["pause"], driver.Events);
        hub.RunReadyWork(2, TimeSpan.FromSeconds(1));
        Assert.Equal(["pause"], driver.Events);
        hub.RunReadyWork(1, TimeSpan.FromSeconds(1));
        Assert.Equal(paused ? ["pause"] : new[] { "pause", "resume" }, driver.Events);
        hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], driver.Events);
    }

    [Fact]
    public void should_copy_separated_slices_into_one_buffer()
    {
        var mark = transport.Order.Reserve();
        var record = new byte[MaxSharedBytes + 1];
        record[1] = 3;
        record[^1] = 5;
        var first = Enqueue(record, 1, 2);
        transport.Order.Enqueue(() => { });
        var last = Enqueue(record, record.Length - 1, record.Length);
        transport.Order.Release(mark);

        Assert.Same(first.Body!.Buffer, last.Body!.Buffer);
        Assert.Equal(new byte[] { 3, 5 }, first.Body.Buffer);
        Assert.Equal(3, first.Body.GetRemainder().ReadByte());
        Assert.Equal(5, last.Body.GetRemainder().ReadByte());
        hub.RunReadyWork();
    }

    [Theory]
    [InlineData(PauseAboveBytes, false)]
    [InlineData(PauseAboveBytes + 1, true)]
    public void should_check_ready_bytes_before_pumping_released_messages(int length, bool pause)
    {
        var mark = transport.Order.Reserve();
        transport.Receive(EncodeLargeLogs(length));
        Assert.Empty(driver.Events);
        transport.Order.Release(mark);
        Assert.Empty(handlers.Events);
        Assert.Equal(pause ? ["pause"] : Array.Empty<string>(), driver.Events);
        hub.RunReadyWork();
        Assert.NotEmpty(handlers.Events);
        Assert.Equal(pause ? ["pause", "resume"] : Array.Empty<string>(), driver.Events);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_check_ready_bytes_when_a_write_wait_ends(bool resume)
    {
        driver.QueuedBytes = FullDriverBytes;
        transport.Receive(EncodeRequest(0, 0));
        transport.Receive(EncodeLargeLogs(PauseAboveBytes + 1));
        Assert.Empty(driver.Events);

        driver.QueuedBytes = 0;
        if (resume)
            transport.ResumeWrites();
        else
            channel.Close();
        Assert.Empty(handlers.Events);
        Assert.Equal(["pause"], driver.Events);
        hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], driver.Events);
    }

    [Fact]
    public void should_dispatch_a_completed_fragment_at_its_original_position()
    {
        var first = transport.Order.Reserve();
        transport.Receive(EncodeLogs(0, "before"));
        var frame = EncodeLog("middle");
        transport.Receive(Encode((writer, encoder) => WriteFragment(writer, encoder, frame, 0, 5)));
        transport.Receive(EncodeLogs(0, "after"));
        transport.Receive(
            Encode((writer, encoder) => WriteFragment(writer, encoder, frame, 5, frame.Length))
        );
        Assert.Empty(handlers.Events);

        transport.Order.Release(first);
        hub.RunReadyWork();
        Assert.Equal(["before", "middle", "after"], handlers.Events);
    }

    [Fact]
    public void should_preserve_order_when_a_byte_pause_releases_another_mark()
    {
        var first = transport.Order.Reserve();
        transport.Receive(EncodeLargeLogs(PauseAboveBytes + 1));
        var second = transport.Order.Reserve();
        transport.Receive(EncodeLogs(0, "second"));
        driver.OnPause = () =>
        {
            transport.Order.Release(second);
            transport.Receive(EncodeLogs(0, "last"));
        };

        transport.Order.Release(first);
        Assert.Equal(["pause"], driver.Events);
        hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], driver.Events);
        Assert.Equal(["second", "last"], handlers.Events[^2..]);
    }

    [Fact]
    public void should_exclude_input_delivered_while_registering_a_write_wait()
    {
        driver.QueuedBytes = FullDriverBytes;
        driver.OnRequest = () => transport.Receive(EncodeLargeLogs(PauseAboveBytes + 1));
        transport.Receive(EncodeRequest(0, 0));
        Assert.Empty(driver.Events);
        Assert.Empty(handlers.Events);

        driver.QueuedBytes = 0;
        transport.ResumeWrites();
        Assert.Equal(["pause"], driver.Events);
        hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], driver.Events);
    }

    [Fact]
    public void should_release_large_records_with_one_small_message_behind_a_fragment()
    {
        var mark = transport.Order.Reserve();
        for (var index = 0; index < 64; index++)
        {
            var text = index.ToString();
            records.Receive(() => EncodeLogs(PaddingBytes, text));
        }

        Assert.InRange(records.MeasureBytes(), 0, MaxSharedBytes);
        Assert.Empty(driver.Events);
        Assert.Empty(handlers.Events);

        transport.Order.Release(mark);
        hub.RunReadyWork();
        Assert.Equal(Enumerable.Range(0, 64).Select(index => index.ToString()), handlers.Events);
        Assert.Equal(0, records.MeasureBytes());
    }

    [Theory]
    [InlineData(MaxSharedBytes, MaxSharedBytes)]
    [InlineData(MaxSharedBytes + 1, 0)]
    public void should_copy_small_messages_only_above_the_shared_limit(
        int recordBytes,
        int retainedBytes
    )
    {
        var mark = transport.Order.Reserve();
        var overhead = EncodeLogs(PaddingBytes, "small").Length - PaddingBytes;
        var length = records.Receive(() => EncodeLogs(recordBytes - overhead, "small"));

        Assert.Equal(recordBytes, length);
        Assert.Equal(retainedBytes, records.MeasureBytes());

        transport.Order.Release(mark);
        hub.RunReadyWork();
        Assert.Equal(["small"], handlers.Events);
    }

    [Fact]
    public void should_share_one_record_between_many_small_messages_behind_a_fragment()
    {
        var mark = transport.Order.Reserve();
        var texts = Enumerable.Repeat("a small but frequent message", 16_000).ToArray();
        var length = records.Receive(() => EncodeLogs(0, texts));

        Assert.True(length > MaxSharedBytes);
        Assert.Equal(length, records.MeasureBytes());
        Assert.Empty(driver.Events);

        transport.Order.Release(mark);
        hub.RunReadyWork();
        Assert.Equal(texts, handlers.Events);
        Assert.Equal(0, records.MeasureBytes());
    }

    [Fact]
    public void should_not_pause_or_reject_large_messages_behind_a_fragment()
    {
        var mark = transport.Order.Reserve();
        var text = new string('a', 60_000);
        for (var index = 0; index < 64; index++)
            records.Receive(() => EncodeLogs(0, text));

        Assert.Empty(driver.Events);
        transport.Order.Release(mark);
        hub.RunReadyWork();
        Assert.Null(channel.CloseReason);
        Assert.Equal(64, handlers.Events.Count);
        Assert.Equal(0, records.MeasureBytes());
    }

    [Fact]
    public void should_release_a_record_whose_large_message_precedes_the_fragment()
    {
        var frame = EncodeLog("fragmented");
        records.Receive(() =>
            Encode(
                (writer, encoder) =>
                {
                    for (var index = 0; index < 8; index++)
                        WriteLog(encoder, new string('a', 60_000));
                    WriteFragment(writer, encoder, frame, 0, 5);
                    WriteLog(encoder, "last");
                }
            )
        );
        hub.RunReadyWork();
        Assert.Equal(8, handlers.Events.Count);
        Assert.Equal(0, records.MeasureBytes());

        records.Receive(() =>
            Encode((writer, encoder) => WriteFragment(writer, encoder, frame, 5, frame.Length))
        );
        hub.RunReadyWork();
        Assert.Equal(["fragmented", "last"], handlers.Events[8..]);
    }

    [Fact]
    public void should_release_records_split_by_the_end_of_an_earlier_fragment()
    {
        var first = transport.Order.Reserve();
        var texts = Enumerable.Repeat(new string('a', 60_000), 8).ToArray();
        var frame = EncodeLog("fragmented");
        records.Receive(() =>
            Encode(
                (writer, encoder) =>
                {
                    foreach (var text in texts)
                        WriteLog(encoder, text);
                    WriteFragment(writer, encoder, frame, 0, 5);
                    foreach (var text in texts[..6])
                        WriteLog(encoder, text);
                    WriteLog(encoder, "last");
                }
            )
        );
        var second = transport.Order.Reserve();
        var length = records.Receive(() => EncodeLogs(0, [.. texts, "after"]));

        transport.Order.Release(first);
        hub.RunReadyWork();
        Assert.Equal(8, handlers.Events.Count);
        Assert.Equal(length, records.MeasureBytes());
        records.Receive(() =>
            Encode((writer, encoder) => WriteFragment(writer, encoder, frame, 5, frame.Length))
        );
        hub.RunReadyWork();
        Assert.Equal(8 + 1 + 7, handlers.Events.Count);

        transport.Order.Release(second);
        hub.RunReadyWork();
        Assert.Equal("after", handlers.Events[^1]);
        Assert.Equal(0, records.MeasureBytes());
    }

    [Fact]
    public void should_release_records_behind_a_write_blocked_request_without_pausing()
    {
        driver.QueuedBytes = FullDriverBytes;
        for (uint id = 0; id < 64; id++)
        {
            var request = id;
            records.Receive(() => EncodeRequest(PaddingBytes, request));
        }

        Assert.InRange(records.MeasureBytes(), 0, MaxSharedBytes);
        Assert.Empty(driver.Events);
        Assert.Empty(driver.SentBatches);

        driver.QueuedBytes = 0;
        transport.ResumeWrites();
        hub.RunReadyWork();
        var frames = ReadFrames();
        Assert.Equal(64, frames.Count);
        Assert.All(frames, frame => Assert.StartsWith("ResponseEnd(", frame));
        Assert.Equal(0, records.MeasureBytes());
    }

    [Fact]
    public void should_release_a_partly_handled_record_once_a_request_blocks()
    {
        records.Receive(() =>
            Encode(
                (_, encoder) =>
                {
                    for (var index = 0; index < 8; index++)
                        WriteLog(encoder, new string('a', 60_000));
                    driver.QueuedBytes = FullDriverBytes;
                    WriteRequest(encoder, 0);
                }
            )
        );

        hub.RunReadyWork();
        Assert.Equal(8, handlers.Events.Count);
        Assert.Equal(0, records.MeasureBytes());
        Assert.Empty(driver.Events);

        driver.QueuedBytes = 0;
        transport.ResumeWrites();
        hub.RunReadyWork();
        Assert.StartsWith("ResponseEnd(id 0,", Assert.Single(ReadFrames()));
    }

    [Theory]
    [InlineData(PauseAboveBytes, new string[0])]
    [InlineData(PauseAboveBytes + 1, new[] { "pause", "resume" })]
    public void should_pause_reads_while_ready_messages_share_too_many_bytes(
        int recordBytes,
        string[] events
    )
    {
        var received = 0;
        handlers.OnAdd = _ =>
        {
            // The dispatch in progress keeps these records in the ready queue.
            received += records.Receive(() => EncodeLargeLogs(PauseAboveBytes / 2));
            received += records.Receive(() => EncodeLargeLogs(recordBytes - received));
            Assert.Equal(events.Take(1), driver.Events);
            Assert.Equal(recordBytes, records.MeasureBytes());
            return new ValueTask<long>(5);
        };
        transport.Receive(EncodeRequest(0, 0));
        hub.RunReadyWork();

        Assert.Equal(recordBytes, received);
        Assert.Equal(events, driver.Events);
        Assert.Equal(0, records.MeasureBytes());
    }

    [Fact]
    public void should_resume_reads_once_a_request_blocks_on_writes()
    {
        handlers.OnAdd = _ =>
        {
            handlers.OnAdd = null;
            records.Receive(() =>
                Encode(
                    (_, encoder) =>
                    {
                        WriteRequest(encoder, 1);
                        for (var index = 0; index < 20; index++)
                            WriteLog(encoder, new string('a', 60_000));
                    }
                )
            );
            Assert.Equal(["pause"], driver.Events);
            driver.QueuedBytes = FullDriverBytes;
            return new ValueTask<long>(5);
        };
        transport.Receive(EncodeRequest(0, 0));
        hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], driver.Events);

        // Input that a blocked request waits behind must still arrive.
        records.Receive(() => EncodeLargeLogs(PauseAboveBytes + 1));
        Assert.Equal(["pause", "resume"], driver.Events);

        driver.QueuedBytes = 0;
        transport.ResumeWrites();
        hub.RunReadyWork();
        Assert.DoesNotContain(ReadFrames(), frame => frame.Contains("Overload"));
        Assert.Equal(["add", "add"], handlers.Events.Where(name => name == "add"));
        Assert.Equal(0, records.MeasureBytes());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_release_every_record_when_the_connection_ends(bool behindFragment)
    {
        if (behindFragment)
            transport.Order.Reserve();
        else
        {
            driver.QueuedBytes = FullDriverBytes;
            transport.Receive(EncodeRequest(0, 0));
        }
        for (var index = 0; index < 3; index++)
            records.Receive(() => EncodeLogs(PaddingBytes, "small"));
        Assert.True(records.MeasureBytes() > 3 * PaddingBytes);

        transport.Disconnect();
        hub.RunReadyWork();

        Assert.Equal(0, records.MeasureBytes());
        Assert.Empty(handlers.Events);
    }

    [Fact]
    public void should_release_every_record_when_the_channel_of_the_fragment_closes()
    {
        var frame = EncodeLog("fragmented");
        transport.Receive(Encode((writer, encoder) => WriteFragment(writer, encoder, frame, 0, 5)));
        for (var index = 0; index < 3; index++)
            records.Receive(() => EncodeLogs(PaddingBytes, "small"));

        channel.Close();
        hub.RunReadyWork();

        Assert.Equal(0, records.MeasureBytes());
        Assert.Empty(handlers.Events);
    }
}
