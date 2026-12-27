namespace Typeport.Duplex.Tests.Pressure;

public class RetentionTests
{
    [Fact]
    public void should_dispatch_a_large_record_inline_without_pausing()
    {
        var fixture = new RetentionSetup();
        fixture.transport.Receive(
            RetentionSetup.EncodeLargeLogs(RetentionSetup.PauseAboveBytes + 1)
        );
        Assert.NotEmpty(fixture.handlers.Events);
        Assert.Empty(fixture.driver.Events);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_count_a_shared_record_once_across_intervening_work(bool withBody)
    {
        var fixture = new RetentionSetup();
        var record = RetentionSetup.EncodeLargeLogs(RetentionSetup.PauseAboveBytes / 2 + 1);
        fixture.handlers.OnAdd = _ =>
        {
            fixture.transport.Receive(record);
            if (withBody)
                fixture.Enqueue(new byte[1], 0, 1);
            else
                fixture.transport.Order.Enqueue(() => { });
            fixture.transport.Receive(record);
            return new ValueTask<long>(5);
        };
        fixture.transport.Receive(RetentionSetup.EncodeRequest(0, 0));
        fixture.hub.RunReadyWork();
        Assert.True(fixture.handlers.Events.Count > 1);
        Assert.Empty(fixture.driver.Events);
    }

    [Theory]
    [InlineData(RetentionSetup.MaxSharedBytes, true)]
    [InlineData(RetentionSetup.MaxSharedBytes - 1, false)]
    public void should_update_read_pressure_on_release_and_after_the_last_reference(
        int remaining,
        bool paused
    )
    {
        var fixture = new RetentionSetup();
        var mark = fixture.transport.Order.Reserve();
        var record = new byte[RetentionSetup.PauseAboveBytes + 1 - remaining];
        var half = record.Length / 2;
        fixture.Enqueue(record, 0, half);
        fixture.transport.Order.Enqueue(() => { });
        fixture.Enqueue(record, half, record.Length);
        fixture.Enqueue(new byte[remaining], 0, remaining);
        Assert.Empty(fixture.driver.Events);
        fixture.transport.Order.Release(mark);
        Assert.Equal(["pause"], fixture.driver.Events);
        fixture.hub.RunReadyWork(2, TimeSpan.FromSeconds(1));
        Assert.Equal(["pause"], fixture.driver.Events);
        fixture.hub.RunReadyWork(1, TimeSpan.FromSeconds(1));
        Assert.Equal(paused ? ["pause"] : new[] { "pause", "resume" }, fixture.driver.Events);
        fixture.hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], fixture.driver.Events);
    }

    [Fact]
    public void should_copy_separated_slices_into_one_buffer()
    {
        var fixture = new RetentionSetup();
        var mark = fixture.transport.Order.Reserve();
        var record = new byte[RetentionSetup.MaxSharedBytes + 1];
        record[1] = 3;
        record[^1] = 5;
        var first = fixture.Enqueue(record, 1, 2);
        fixture.transport.Order.Enqueue(() => { });
        var last = fixture.Enqueue(record, record.Length - 1, record.Length);
        fixture.transport.Order.Release(mark);

        Assert.Same(first.Body!.Buffer, last.Body!.Buffer);
        Assert.Equal(new byte[] { 3, 5 }, first.Body.Buffer);
        Assert.Equal(3, first.Body.GetRemainder().ReadByte());
        Assert.Equal(5, last.Body.GetRemainder().ReadByte());
        fixture.hub.RunReadyWork();
    }

    [Theory]
    [InlineData(RetentionSetup.PauseAboveBytes, false)]
    [InlineData(RetentionSetup.PauseAboveBytes + 1, true)]
    public void should_check_ready_bytes_before_pumping_released_messages(int length, bool pause)
    {
        var fixture = new RetentionSetup();
        var mark = fixture.transport.Order.Reserve();
        fixture.transport.Receive(RetentionSetup.EncodeLargeLogs(length));
        Assert.Empty(fixture.driver.Events);
        fixture.transport.Order.Release(mark);
        Assert.Empty(fixture.handlers.Events);
        Assert.Equal(pause ? ["pause"] : Array.Empty<string>(), fixture.driver.Events);
        fixture.hub.RunReadyWork();
        Assert.NotEmpty(fixture.handlers.Events);
        Assert.Equal(pause ? ["pause", "resume"] : Array.Empty<string>(), fixture.driver.Events);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_check_ready_bytes_when_a_write_wait_ends(bool resume)
    {
        var fixture = new RetentionSetup();
        fixture.driver.QueuedBytes = RetentionSetup.FullDriverBytes;
        fixture.transport.Receive(RetentionSetup.EncodeRequest(0, 0));
        fixture.transport.Receive(
            RetentionSetup.EncodeLargeLogs(RetentionSetup.PauseAboveBytes + 1)
        );
        Assert.Empty(fixture.driver.Events);

        fixture.driver.QueuedBytes = 0;
        if (resume)
            fixture.transport.ResumeWrites();
        else
            fixture.channel.Close();
        Assert.Empty(fixture.handlers.Events);
        Assert.Equal(["pause"], fixture.driver.Events);
        fixture.hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], fixture.driver.Events);
    }

    [Fact]
    public void should_dispatch_a_completed_fragment_at_its_original_position()
    {
        var fixture = new RetentionSetup();
        var first = fixture.transport.Order.Reserve();
        fixture.transport.Receive(RetentionSetup.EncodeLogs(0, "before"));
        var frame = RetentionSetup.EncodeLog("middle");
        fixture.transport.Receive(
            RetentionSetup.Encode(
                (writer, encoder) => RetentionSetup.WriteFragment(writer, encoder, frame, 0, 5)
            )
        );
        fixture.transport.Receive(RetentionSetup.EncodeLogs(0, "after"));
        fixture.transport.Receive(
            RetentionSetup.Encode(
                (writer, encoder) =>
                    RetentionSetup.WriteFragment(writer, encoder, frame, 5, frame.Length)
            )
        );
        Assert.Empty(fixture.handlers.Events);

        fixture.transport.Order.Release(first);
        fixture.hub.RunReadyWork();
        Assert.Equal(["before", "middle", "after"], fixture.handlers.Events);
    }

    [Fact]
    public void should_preserve_order_when_a_byte_pause_releases_another_mark()
    {
        var fixture = new RetentionSetup();
        var first = fixture.transport.Order.Reserve();
        fixture.transport.Receive(
            RetentionSetup.EncodeLargeLogs(RetentionSetup.PauseAboveBytes + 1)
        );
        var second = fixture.transport.Order.Reserve();
        fixture.transport.Receive(RetentionSetup.EncodeLogs(0, "second"));
        fixture.driver.OnPause = () =>
        {
            fixture.transport.Order.Release(second);
            fixture.transport.Receive(RetentionSetup.EncodeLogs(0, "last"));
        };

        fixture.transport.Order.Release(first);
        Assert.Equal(["pause"], fixture.driver.Events);
        fixture.hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], fixture.driver.Events);
        Assert.Equal(["second", "last"], fixture.handlers.Events[^2..]);
    }

    [Fact]
    public void should_exclude_input_delivered_while_registering_a_write_wait()
    {
        var fixture = new RetentionSetup();
        fixture.driver.QueuedBytes = RetentionSetup.FullDriverBytes;
        fixture.driver.OnRequest = () =>
            fixture.transport.Receive(
                RetentionSetup.EncodeLargeLogs(RetentionSetup.PauseAboveBytes + 1)
            );
        fixture.transport.Receive(RetentionSetup.EncodeRequest(0, 0));
        Assert.Empty(fixture.driver.Events);
        Assert.Empty(fixture.handlers.Events);

        fixture.driver.QueuedBytes = 0;
        fixture.transport.ResumeWrites();
        Assert.Equal(["pause"], fixture.driver.Events);
        fixture.hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], fixture.driver.Events);
    }

    [Fact]
    public void should_release_large_records_with_one_small_message_behind_a_fragment()
    {
        var fixture = new RetentionSetup();
        var mark = fixture.transport.Order.Reserve();
        for (var index = 0; index < 64; index++)
        {
            var text = index.ToString();
            fixture.records.Receive(() =>
                RetentionSetup.EncodeLogs(RetentionSetup.PaddingBytes, text)
            );
        }

        Assert.InRange(fixture.records.MeasureBytes(), 0, RetentionSetup.MaxSharedBytes);
        Assert.Empty(fixture.driver.Events);
        Assert.Empty(fixture.handlers.Events);

        fixture.transport.Order.Release(mark);
        fixture.hub.RunReadyWork();
        Assert.Equal(
            Enumerable.Range(0, 64).Select(index => index.ToString()),
            fixture.handlers.Events
        );
        Assert.Equal(0, fixture.records.MeasureBytes());
    }

    [Theory]
    [InlineData(RetentionSetup.MaxSharedBytes, RetentionSetup.MaxSharedBytes)]
    [InlineData(RetentionSetup.MaxSharedBytes + 1, 0)]
    public void should_copy_small_messages_only_above_the_shared_limit(
        int recordBytes,
        int retainedBytes
    )
    {
        var fixture = new RetentionSetup();
        var mark = fixture.transport.Order.Reserve();
        var overhead =
            RetentionSetup.EncodeLogs(RetentionSetup.PaddingBytes, "small").Length
            - RetentionSetup.PaddingBytes;
        var length = fixture.records.Receive(() =>
            RetentionSetup.EncodeLogs(recordBytes - overhead, "small")
        );

        Assert.Equal(recordBytes, length);
        Assert.Equal(retainedBytes, fixture.records.MeasureBytes());

        fixture.transport.Order.Release(mark);
        fixture.hub.RunReadyWork();
        Assert.Equal(["small"], fixture.handlers.Events);
    }

    [Fact]
    public void should_share_one_record_between_many_small_messages_behind_a_fragment()
    {
        var fixture = new RetentionSetup();
        var mark = fixture.transport.Order.Reserve();
        var texts = Enumerable.Repeat("a small but frequent message", 16_000).ToArray();
        var length = fixture.records.Receive(() => RetentionSetup.EncodeLogs(0, texts));

        Assert.True(length > RetentionSetup.MaxSharedBytes);
        Assert.Equal(length, fixture.records.MeasureBytes());
        Assert.Empty(fixture.driver.Events);

        fixture.transport.Order.Release(mark);
        fixture.hub.RunReadyWork();
        Assert.Equal(texts, fixture.handlers.Events);
        Assert.Equal(0, fixture.records.MeasureBytes());
    }

    [Fact]
    public void should_not_pause_or_reject_large_messages_behind_a_fragment()
    {
        var fixture = new RetentionSetup();
        var mark = fixture.transport.Order.Reserve();
        var text = new string('a', 60_000);
        for (var index = 0; index < 64; index++)
            fixture.records.Receive(() => RetentionSetup.EncodeLogs(0, text));

        Assert.Empty(fixture.driver.Events);
        fixture.transport.Order.Release(mark);
        fixture.hub.RunReadyWork();
        Assert.Null(fixture.channel.CloseReason);
        Assert.Equal(64, fixture.handlers.Events.Count);
        Assert.Equal(0, fixture.records.MeasureBytes());
    }

    [Fact]
    public void should_release_a_record_whose_large_message_precedes_the_fragment()
    {
        var fixture = new RetentionSetup();
        var frame = RetentionSetup.EncodeLog("fragmented");
        fixture.records.Receive(() =>
            RetentionSetup.Encode(
                (writer, encoder) =>
                {
                    for (var index = 0; index < 8; index++)
                        RetentionSetup.WriteLog(encoder, new string('a', 60_000));
                    RetentionSetup.WriteFragment(writer, encoder, frame, 0, 5);
                    RetentionSetup.WriteLog(encoder, "last");
                }
            )
        );
        fixture.hub.RunReadyWork();
        Assert.Equal(8, fixture.handlers.Events.Count);
        Assert.Equal(0, fixture.records.MeasureBytes());

        fixture.records.Receive(() =>
            RetentionSetup.Encode(
                (writer, encoder) =>
                    RetentionSetup.WriteFragment(writer, encoder, frame, 5, frame.Length)
            )
        );
        fixture.hub.RunReadyWork();
        Assert.Equal(["fragmented", "last"], fixture.handlers.Events[8..]);
    }

    [Fact]
    public void should_release_records_split_by_the_end_of_an_earlier_fragment()
    {
        var fixture = new RetentionSetup();
        var first = fixture.transport.Order.Reserve();
        var texts = Enumerable.Repeat(new string('a', 60_000), 8).ToArray();
        var frame = RetentionSetup.EncodeLog("fragmented");
        fixture.records.Receive(() =>
            RetentionSetup.Encode(
                (writer, encoder) =>
                {
                    foreach (var text in texts)
                        RetentionSetup.WriteLog(encoder, text);
                    RetentionSetup.WriteFragment(writer, encoder, frame, 0, 5);
                    foreach (var text in texts[..6])
                        RetentionSetup.WriteLog(encoder, text);
                    RetentionSetup.WriteLog(encoder, "last");
                }
            )
        );
        var second = fixture.transport.Order.Reserve();
        var length = fixture.records.Receive(() =>
            RetentionSetup.EncodeLogs(0, [.. texts, "after"])
        );

        fixture.transport.Order.Release(first);
        fixture.hub.RunReadyWork();
        Assert.Equal(8, fixture.handlers.Events.Count);
        Assert.Equal(length, fixture.records.MeasureBytes());
        fixture.records.Receive(() =>
            RetentionSetup.Encode(
                (writer, encoder) =>
                    RetentionSetup.WriteFragment(writer, encoder, frame, 5, frame.Length)
            )
        );
        fixture.hub.RunReadyWork();
        Assert.Equal(8 + 1 + 7, fixture.handlers.Events.Count);

        fixture.transport.Order.Release(second);
        fixture.hub.RunReadyWork();
        Assert.Equal("after", fixture.handlers.Events[^1]);
        Assert.Equal(0, fixture.records.MeasureBytes());
    }

    [Fact]
    public void should_release_records_behind_a_write_blocked_request_without_pausing()
    {
        var fixture = new RetentionSetup();
        fixture.driver.QueuedBytes = RetentionSetup.FullDriverBytes;
        for (uint id = 0; id < 64; id++)
        {
            var request = id;
            fixture.records.Receive(() =>
                RetentionSetup.EncodeRequest(RetentionSetup.PaddingBytes, request)
            );
        }

        Assert.InRange(fixture.records.MeasureBytes(), 0, RetentionSetup.MaxSharedBytes);
        Assert.Empty(fixture.driver.Events);
        Assert.Empty(fixture.driver.SentBatches);

        fixture.driver.QueuedBytes = 0;
        fixture.transport.ResumeWrites();
        fixture.hub.RunReadyWork();
        var frames = fixture.ReadFrames();
        Assert.Equal(64, frames.Count);
        Assert.All(frames, frame => Assert.StartsWith("ResponseEnd(", frame));
        Assert.Equal(0, fixture.records.MeasureBytes());
    }

    [Fact]
    public void should_release_a_partly_handled_record_once_a_request_blocks()
    {
        var fixture = new RetentionSetup();
        fixture.records.Receive(() =>
            RetentionSetup.Encode(
                (_, encoder) =>
                {
                    for (var index = 0; index < 8; index++)
                        RetentionSetup.WriteLog(encoder, new string('a', 60_000));
                    fixture.driver.QueuedBytes = RetentionSetup.FullDriverBytes;
                    RetentionSetup.WriteRequest(encoder, 0);
                }
            )
        );

        fixture.hub.RunReadyWork();
        Assert.Equal(8, fixture.handlers.Events.Count);
        Assert.Equal(0, fixture.records.MeasureBytes());
        Assert.Empty(fixture.driver.Events);

        fixture.driver.QueuedBytes = 0;
        fixture.transport.ResumeWrites();
        fixture.hub.RunReadyWork();
        Assert.StartsWith("ResponseEnd(id 0,", Assert.Single(fixture.ReadFrames()));
    }

    [Theory]
    [InlineData(RetentionSetup.PauseAboveBytes, new string[0])]
    [InlineData(RetentionSetup.PauseAboveBytes + 1, new[] { "pause", "resume" })]
    public void should_pause_reads_while_ready_messages_share_too_many_bytes(
        int recordBytes,
        string[] events
    )
    {
        var fixture = new RetentionSetup();
        var received = 0;
        fixture.handlers.OnAdd = _ =>
        {
            // The dispatch in progress keeps these records in the ready queue.
            received += fixture.records.Receive(() =>
                RetentionSetup.EncodeLargeLogs(RetentionSetup.PauseAboveBytes / 2)
            );
            received += fixture.records.Receive(() =>
                RetentionSetup.EncodeLargeLogs(recordBytes - received)
            );
            Assert.Equal(events.Take(1), fixture.driver.Events);
            Assert.Equal(recordBytes, fixture.records.MeasureBytes());
            return new ValueTask<long>(5);
        };
        fixture.transport.Receive(RetentionSetup.EncodeRequest(0, 0));
        fixture.hub.RunReadyWork();

        Assert.Equal(recordBytes, received);
        Assert.Equal(events, fixture.driver.Events);
        Assert.Equal(0, fixture.records.MeasureBytes());
    }

    [Fact]
    public void should_resume_reads_once_a_request_blocks_on_writes()
    {
        var fixture = new RetentionSetup();
        fixture.handlers.OnAdd = _ =>
        {
            fixture.handlers.OnAdd = null;
            fixture.records.Receive(() =>
                RetentionSetup.Encode(
                    (_, encoder) =>
                    {
                        RetentionSetup.WriteRequest(encoder, 1);
                        for (var index = 0; index < 20; index++)
                            RetentionSetup.WriteLog(encoder, new string('a', 60_000));
                    }
                )
            );
            Assert.Equal(["pause"], fixture.driver.Events);
            fixture.driver.QueuedBytes = RetentionSetup.FullDriverBytes;
            return new ValueTask<long>(5);
        };
        fixture.transport.Receive(RetentionSetup.EncodeRequest(0, 0));
        fixture.hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], fixture.driver.Events);

        // Input that a blocked request waits behind must still arrive.
        fixture.records.Receive(() =>
            RetentionSetup.EncodeLargeLogs(RetentionSetup.PauseAboveBytes + 1)
        );
        Assert.Equal(["pause", "resume"], fixture.driver.Events);

        fixture.driver.QueuedBytes = 0;
        fixture.transport.ResumeWrites();
        fixture.hub.RunReadyWork();
        Assert.DoesNotContain(fixture.ReadFrames(), frame => frame.Contains("Overload"));
        Assert.Equal(["add", "add"], fixture.handlers.Events.Where(name => name == "add"));
        Assert.Equal(0, fixture.records.MeasureBytes());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_release_every_record_when_the_connection_ends(bool behindFragment)
    {
        var fixture = new RetentionSetup();
        if (behindFragment)
            fixture.transport.Order.Reserve();
        else
        {
            fixture.driver.QueuedBytes = RetentionSetup.FullDriverBytes;
            fixture.transport.Receive(RetentionSetup.EncodeRequest(0, 0));
        }
        for (var index = 0; index < 3; index++)
            fixture.records.Receive(() =>
                RetentionSetup.EncodeLogs(RetentionSetup.PaddingBytes, "small")
            );
        Assert.True(fixture.records.MeasureBytes() > 3 * RetentionSetup.PaddingBytes);

        fixture.transport.Disconnect();
        fixture.hub.RunReadyWork();

        Assert.Equal(0, fixture.records.MeasureBytes());
        Assert.Empty(fixture.handlers.Events);
    }

    [Fact]
    public void should_release_every_record_when_the_channel_of_the_fragment_closes()
    {
        var fixture = new RetentionSetup();
        var frame = RetentionSetup.EncodeLog("fragmented");
        fixture.transport.Receive(
            RetentionSetup.Encode(
                (writer, encoder) => RetentionSetup.WriteFragment(writer, encoder, frame, 0, 5)
            )
        );
        for (var index = 0; index < 3; index++)
            fixture.records.Receive(() =>
                RetentionSetup.EncodeLogs(RetentionSetup.PaddingBytes, "small")
            );

        fixture.channel.Close();
        fixture.hub.RunReadyWork();

        Assert.Equal(0, fixture.records.MeasureBytes());
        Assert.Empty(fixture.handlers.Events);
    }
}
