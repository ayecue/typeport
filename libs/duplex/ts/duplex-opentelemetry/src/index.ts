export { SCOPE_NAME } from './names.js';
export { observeChannelMetrics, observeTransportMetrics } from './metrics/observation.js';
export type { MetricObservation } from './metrics/collection.js';
export { addLogEvents } from './spans/events.js';
export { traceRequest, type RequestOptions } from './spans/request.js';
