using System.Diagnostics;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.OpenTelemetry.Tests.Support;
using static Typeport.Duplex.OpenTelemetry.Tests.Support.TraceCapture;

namespace Typeport.Duplex.OpenTelemetry.Tests;

[Collection(DuplexTelemetry.Scope)]
public sealed class TracingTests
{
    [Fact]
    public async Task should_use_an_explicit_application_parent_and_restore_the_ambient_activity()
    {
        var spans = new List<Activity>();
        using var provider = CreateProvider(spans);
        using var telemetry = new DuplexTelemetry();
        using var ambient = new Activity("outer").Start();
        var parent = new ActivityContext(
            ActivityTraceId.CreateRandom(),
            ActivitySpanId.CreateRandom(),
            ActivityTraceFlags.Recorded,
            isRemote: true
        );

        var result = await telemetry.TraceRequestAsync(
            "Add",
            ActivityKind.Server,
            async () =>
            {
                await Task.Yield();
                return await telemetry.TraceRequestAsync(
                    "Confirm",
                    ActivityKind.Client,
                    () => Task.FromResult(42)
                );
            },
            parent
        );

        Assert.Equal(42, result);
        Assert.Same(ambient, Activity.Current);
        Assert.Equal(2, spans.Count);
        var server = spans[1];
        var client = spans[0];
        Assert.Equal(ActivityKind.Server, server.Kind);
        Assert.Equal(parent.TraceId, server.TraceId);
        Assert.Equal(parent.SpanId, server.ParentSpanId);
        Assert.Equal(ActivityKind.Client, client.Kind);
        Assert.Equal(server.SpanId, client.ParentSpanId);
        Assert.Equal("Add", server.GetTagItem("rpc.method"));
        Assert.Equal("Confirm", client.GetTagItem("rpc.method"));
        Assert.All(
            spans,
            span =>
            {
                Assert.Equal("typeport.duplex", span.Source.Name);
                Assert.Equal("typeport.duplex.request", span.OperationName);
                Assert.Equal(ActivityStatusCode.Ok, span.Status);
                Assert.Null(span.GetTagItem("error.type"));
                Assert.Single(span.TagObjects);
            }
        );
    }

    [Fact]
    public async Task should_trace_a_reverse_request_from_provider_to_client()
    {
        var spans = new List<Activity>();
        using var provider = CreateProvider(spans);
        using var telemetry = new DuplexTelemetry();
        var source = new TransportSource();
        Assert.True(source.TryTakeLogReader(out var log));
        source.Events.CreateRoute(1, Role.Provider).RecordActivation(new(1, 0), new(1, 0));
        source.Events.CreateRoute(2, Role.Client).RecordActivation(new(1, 0), new(1, 0));
        var entries = new LogEvent[2];
        Assert.Equal(2, log.Read(entries));

        var result = await telemetry.TraceRequestAsync(
            "Confirm",
            ActivityKind.Client,
            () =>
            {
                Activity.Current.AddLogEvent(entries[0]);
                return telemetry.TraceRequestAsync(
                    "Confirm",
                    ActivityKind.Server,
                    () =>
                    {
                        Activity.Current.AddLogEvent(entries[1]);
                        return Task.FromResult(CallResult<bool, string>.CreateSuccess(true));
                    }
                );
            }
        );

        Assert.True(result.Value);
        Assert.Equal(2, spans.Count);
        Assert.Equal(ActivityKind.Client, spans[1].Kind);
        Assert.Equal(ActivityKind.Server, spans[0].Kind);
        Assert.Equal(spans[1].SpanId, spans[0].ParentSpanId);
        Assert.Contains(
            Assert.Single(spans[1].Events).Tags,
            tag => tag is { Key: "typeport.duplex.role", Value: "provider" }
        );
        Assert.Contains(
            Assert.Single(spans[0].Events).Tags,
            tag => tag is { Key: "typeport.duplex.role", Value: "client" }
        );
        Assert.All(spans, span => Assert.Equal(ActivityStatusCode.Ok, span.Status));
    }

    [Fact]
    public async Task should_report_declared_failures_exceptions_and_cancellation_without_their_contents()
    {
        var spans = new List<Activity>();
        using var provider = CreateProvider(spans);
        using var telemetry = new DuplexTelemetry();
        var error = new InvalidOperationException("private message");
        var callResult = await telemetry.TraceRequestAsync(
            "Divide",
            ActivityKind.Client,
            () => Task.FromResult(CallResult<int, string>.Fail("private result"))
        );
        Assert.Equal("private result", callResult.Failure);
        var exception = await Assert.ThrowsAsync<InvalidOperationException>(() =>
            telemetry.TraceRequestAsync<int>("Divide", ActivityKind.Server, () => throw error)
        );
        Assert.Same(error, exception);
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
            telemetry.TraceRequestAsync(
                "Divide",
                ActivityKind.Client,
                () => Task.FromCanceled<int>(new(true))
            )
        );

        await telemetry.TraceRequestAsync(
            "Divide",
            ActivityKind.Server,
            () => Task.FromResult(false),
            isFailure: value => !value
        );
        Assert.Equal(
            ["failure", "InvalidOperationException", "TaskCanceledException", "failure"],
            spans.Select(span => span.GetTagItem("error.type") as string)
        );
        Assert.All(
            spans,
            span =>
            {
                Assert.Equal(ActivityStatusCode.Error, span.Status);
                Assert.Null(span.StatusDescription);
                Assert.Empty(span.Events);
                Assert.Equal("Divide", span.GetTagItem("rpc.method"));
                Assert.Equal(2, span.TagObjects.Count());
            }
        );
    }

    [Theory]
    [InlineData(ErrorCode.ConnectionLoss, "connection_loss")]
    [InlineData(ErrorCode.UnsupportedVersion, "unsupported_version")]
    [InlineData((ErrorCode)9999, "ChannelException")]
    public async Task should_only_export_known_channel_reasons(ErrorCode code, string expectedTag)
    {
        var spans = new List<Activity>();
        using var provider = CreateProvider(spans);
        using var telemetry = new DuplexTelemetry();
        var error = ChannelException.CreateChannelEnd(code);
        var exception = await Assert.ThrowsAsync<ChannelException>(() =>
            telemetry.TraceRequestAsync(
                "Confirm",
                ActivityKind.Client,
                () => Task.FromException<bool>(error)
            )
        );
        Assert.Same(error, exception);
        var span = Assert.Single(spans);
        Assert.Equal(ActivityStatusCode.Error, span.Status);
        Assert.Equal(expectedTag, span.GetTagItem("error.type"));
        Assert.Null(span.StatusDescription);
        Assert.Empty(span.Events);
    }

    [Fact]
    public async Task should_run_the_application_without_a_listener()
    {
        using var telemetry = new DuplexTelemetry();
        Assert.Null(telemetry.StartRequest("Add", ActivityKind.Client));
        Assert.Equal(
            3,
            await telemetry.TraceRequestAsync("Add", ActivityKind.Client, () => Task.FromResult(3))
        );
        Assert.Throws<ArgumentException>(() => telemetry.StartRequest(" ", ActivityKind.Server));
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            telemetry.StartRequest("Add", ActivityKind.Producer)
        );
    }

    [Fact]
    public void should_translate_bounded_log_entries_without_sequences_versions_or_channel_ids()
    {
        var spans = new List<Activity>();
        using var provider = CreateProvider(spans);
        using var telemetry = new DuplexTelemetry();
        var source = new TransportSource(capacity: 9);
        Assert.True(source.TryTakeLogReader(out var log));
        Assert.False(source.TryTakeLogReader(out _));
        var route = source.Events.CreateRoute(789, Role.Provider);
        route.RecordDegradation();
        route.RecordActivation(new(1, 0), new(1, 4));
        route.RecordDegradation();
        route.RecordRecovery();
        route.RecordSessionEnd(ErrorCode.Timeout);
        route.RecordHandshakeFailure(HandshakeState.InFlight, ErrorCode.Timeout);
        route.RecordRefusal(HandshakeState.Validating, ErrorCode.Denial);
        route.RecordClose(ErrorCode.Overload, HandshakeState.Success, isLocal: false);
        route.RecordClose(ErrorCode.Overload, HandshakeState.Success, isLocal: true);
        source.Events.BeginEnd(ErrorCode.ConnectionLoss, FailureCategory.Read);
        source.Events.FinishEnd();

        Assert.Equal(1, log.LostEvents);
        using (var activity = telemetry.StartRequest("Open", ActivityKind.Server))
        {
            var entries = new LogEvent[9];
            Assert.Equal(9, log.Read(entries));
            foreach (var entry in entries)
                activity.AddLogEvent(entry);
        }

        var events = Assert.Single(spans).Events.ToArray();
        Assert.Equal(
            [
                "typeport.duplex.session_activated",
                "typeport.duplex.health_unhealthy",
                "typeport.duplex.health_recovered",
                "typeport.duplex.session_ended",
                "typeport.duplex.handshake_failure",
                "typeport.duplex.handshake_refused",
                "typeport.duplex.channel_closed",
                "typeport.duplex.channel_closed_for_overload",
                "typeport.duplex.transport_error",
            ],
            events.Select(entry => entry.Name)
        );
        Assert.All(
            events,
            entry =>
                Assert.All(
                    entry.Tags,
                    tag =>
                        Assert.True(
                            tag.Key
                                is "typeport.duplex.role"
                                    or "typeport.duplex.level"
                                    or "typeport.duplex.reason"
                                    or "typeport.duplex.failure_category"
                                    or "typeport.duplex.handshake_state"
                        )
                )
        );
        Assert.Contains(
            events[0].Tags,
            tag => tag is { Key: "typeport.duplex.role", Value: "provider" }
        );
        Assert.Contains(
            events[0].Tags,
            tag => tag is { Key: "typeport.duplex.level", Value: "information" }
        );
        Assert.Contains(
            events[5].Tags,
            tag => tag is { Key: "typeport.duplex.handshake_state", Value: "validating" }
        );
        Assert.Contains(
            events[7].Tags,
            tag => tag is { Key: "typeport.duplex.reason", Value: "overload" }
        );
        Assert.Contains(
            events[8].Tags,
            tag => tag is { Key: "typeport.duplex.level", Value: "warning" }
        );
        Assert.Contains(
            events[8].Tags,
            tag => tag is { Key: "typeport.duplex.reason", Value: "connection_loss" }
        );
        Assert.Contains(
            events[8].Tags,
            tag => tag is { Key: "typeport.duplex.failure_category", Value: "read" }
        );
    }

    [Fact]
    public void should_distinguish_a_clean_transport_end()
    {
        var spans = new List<Activity>();
        using var provider = CreateProvider(spans);
        using var telemetry = new DuplexTelemetry();
        var source = new TransportSource();
        Assert.True(source.TryTakeLogReader(out var log));
        source.Events.BeginEnd(ErrorCode.ClosedChannel, null);
        source.Events.FinishEnd();
        var entries = new LogEvent[1];
        Assert.Equal(1, log.Read(entries));
        using (var activity = telemetry.StartRequest("Close", ActivityKind.Client))
            activity.AddLogEvent(entries[0]);
        Assert.Equal(
            "typeport.duplex.transport_ended",
            Assert.Single(Assert.Single(spans).Events).Name
        );
    }
}
