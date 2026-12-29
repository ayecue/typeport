# Duplex monitoring

Enable transport metrics, channel metrics and the bounded event log independently when creating a transport or channel. All three default to off. The optional OpenTelemetry adapters use the application's SDK. Configure its exporter, sampling and shutdown in the host. Keep exporter I/O off the Duplex owner thread.

| Runtime                                               | Metrics                                                                                                              | Request spans                         |
| ----------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- | ------------------------------------- |
| [Rust](../libs/duplex/rs/duplex-opentelemetry/)       | Register each reader once with `Metrics`. Call `record()` on the owner thread.                                       | `RequestSpan::start`                  |
| [TypeScript](../libs/duplex/ts/duplex-opentelemetry/) | Register readers with `observeTransportMetrics` and `observeChannelMetrics`. The SDK samples them during collection. | `traceRequest`                        |
| [.NET](../libs/duplex/dotnet/duplex-opentelemetry/)   | Call `DuplexTelemetry.Record` on the hub owner. Pass the channel's role and set `detailed: true` for credit counts.  | `TraceRequestAsync` or `StartRequest` |

Use the instrumentation scope `typeport.duplex`. Share a meter across readers. In Rust and .NET, sample periodically and once after close, then flush the SDK before disposing the adapter. TypeScript automatically retires ended readers at collection. Call `dispose()` on each registration to stop sampling early.

## Metrics

Append each name to `typeport.duplex.transport.` or `typeport.duplex.channel.`. Counters include activity before the first sample and retain totals after close. Gauges sum live readings. Unavailable readings are omitted. TypeScript resets a previously reported gauge to zero when its last source drops out, so cumulative exporters do not retain stale occupancy. Channel measurements use `typeport.duplex.role` (`client` or `provider`). Byte units are `By`; counts use `1`.

| Group     | Kind     | Names                                                                                                                    |
| --------- | -------- | ------------------------------------------------------------------------------------------------------------------------ |
| Transport | Counters | `records_received`, `bytes_received`, `records_submitted`, `bytes_submitted`, `records_completed`, `submission_failures` |
| Transport | Counters | `invalid_batches`, `malformed_slices`, `unrouted_slices`, `capacity_requests`, `read_pauses`                             |
| Transport | Gauges   | `ordered_bytes`, `pending_strategy_bytes`, `reserved_bytes` (Rust and TypeScript), `driver_bytes_last_observed`          |
| Transport | Gauges   | `submitted_record_pending`, `waiting_for_capacity`, `read_pause_active`, `ready_dispatch_work`, `attached_channels`      |
| Channel   | Counters | `sessions_started`, `sessions_ended`, `overload_returns`, `overload_closes`, `invalid_notifications`                     |
| Channel   | Gauges   | `preconnection_messages`, `outbound_requests`, `inbound_requests`, `waiting_for_credit`                                  |

`records_completed` requires tracked driver writes. `submission_failures` counts reported write failures. `driver_bytes_last_observed` reflects the last capacity check. The three transport flags count transports in that state. `waiting_for_credit` requires a scan of active requests.

## Traces

Wrap the call or handler in a `typeport.duplex.request` span. Set `rpc.method` to a fixed protocol message name. The sender uses a client span and the handler uses a server span, including reverse requests. Consume streams inside the span. Failures set error status and `error.type`; avoid application error names that contain user data.

The adapter inherits the active context unless the application supplies a parent. To join a trace across peers, propagate context through application metadata and pass the extracted parent to the receiving handler. Duplex adds no trace fields to the wire.

Use `record_event`, `addLogEvents` or `AddLogEvent` to attach selected log entries. A transport log can contain several concurrent calls. Use a connection span for entries that cannot be attributed to one call. Event attributes use the `typeport.duplex.` prefix: `level`, `role`, `reason`, `failure_category` and `handshake_state` when available. Event timestamps record when the adapter adds the entry. All three runtimes report `idle` before a handshake, `in_flight` while the client awaits a response, `validating` while the provider decides, `processing` while preparing or submitting handshake output, and `success` once the session is active.
