export const TRANSPORT_COUNTERS = {
  records_received: '1',
  bytes_received: 'By',
  records_submitted: '1',
  bytes_submitted: 'By',
  records_completed: '1',
  invalid_batches: '1',
  malformed_slices: '1',
  unrouted_slices: '1',
  capacity_requests: '1',
  read_pauses: '1'
};
export const TRANSPORT_GAUGES = {
  ordered_bytes: 'By',
  reserved_bytes: 'By',
  pending_strategy_bytes: 'By',
  driver_bytes_last_observed: 'By',
  submitted_record_pending: '1',
  waiting_for_capacity: '1',
  read_pause_active: '1',
  ready_dispatch_work: '1',
  attached_channels: '1'
};
export const CHANNEL_COUNTERS = [
  'sessions_started',
  'sessions_ended',
  'overload_returns',
  'overload_closes',
  'invalid_notifications'
];
export const CHANNEL_GAUGES = ['preconnection_messages', 'outbound_requests', 'inbound_requests', 'waiting_for_credit'];
