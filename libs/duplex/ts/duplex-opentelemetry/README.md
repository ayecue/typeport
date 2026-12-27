# @typeport/duplex-opentelemetry

Exports Duplex metrics through OpenTelemetry and records requests as spans. The application supplies the `Meter` and `Tracer` and configures the SDK and exporters. [Monitoring](https://github.com/ayecue/typeport/blob/main/docs/monitoring.md) lists the instruments and attributes.

```sh
npm install @typeport/duplex-opentelemetry @opentelemetry/api @typeport/duplex-core @typeport/duplex-transport \
  @typeport/duplex-metrics-transport @typeport/duplex-metrics-channel @typeport/duplex-event-log
```

## Metrics

Register the SDK before obtaining the meter. Given a prepared driver and the generated calculator client:

```ts
const meter = metrics.getMeter(SCOPE_NAME);
const owner = Transport.prepare(driver, {
  metrics: collectTransportMetrics,
  logger: createEventLog({ level: LogLevel.Information })
});
const user = new UserChannel(owner.transport, { metrics: collectChannelMetrics });

observeTransportMetrics(meter, getTransportMetrics(owner.transport)!);
observeChannelMetrics(meter, getChannelMetrics(user)!);
owner.start();
```

The SDK samples each reader once per collection. Observation stops when the transport or channel ends or when you call `dispose()` on the last registration for that reader.

## Requests

```ts
const tracer = trace.getTracer(SCOPE_NAME);
const parent = trace.setSpan(context.active(), applicationSpan);
const sum = await traceRequest(tracer, { method: 'Add', kind: SpanKind.CLIENT, parent }, () =>
  user.send(new Add({ a: 1n, b: 2n }))
);
```

Without `parent`, the active context is used. In a handler, use `SpanKind.SERVER`. `method` is the message name from the protocol definition.

The span ends when the callback returns or its `Promise` settles. Use an `async` callback to consume a stream or await another kind of thenable. Duplex doesn't transmit the trace context to the other peer.

## Events

Take the log reader once. Each call to `read()` drains the available entries. `addLogEvents` timestamps them when it adds them to the span:

```ts
const logReader = takeLogReader(owner.transport);

addLogEvents(applicationSpan, logReader?.read() ?? []);
```

The log covers all channels of the transport, so use a span that covers the connection.
