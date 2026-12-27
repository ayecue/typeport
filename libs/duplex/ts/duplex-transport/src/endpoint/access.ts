import type { EndpointDispatch } from '../dispatch/endpoint.js';
import type { EndpointWriter } from './output/writer.js';

export type CapacityAccess = Pick<
  EndpointWriter,
  | 'hasCapacity'
  | 'hasWaitingWriters'
  | 'requestCapacity'
  | 'refreshCapacity'
  | 'tryAcquireBuildSlot'
  | 'releaseBuildSlot'
  | 'requestBuildSlot'
>;

export type FrameWriter = Pick<EndpointWriter, 'begin' | 'tryBegin' | 'release'>;

export type DispatchAccess = Pick<EndpointDispatch, 'hasQueuedWork' | 'enqueue' | 'resumeDispatch'>;

export type FragmentMarkAccess = Pick<EndpointDispatch, 'reserveMark' | 'releaseMark'>;

export type DeliveryAccess = Pick<
  EndpointWriter,
  'bindDelivery' | 'getDeliveryLimit' | 'submitDelivery' | 'invalidateDelivery' | 'flushDelivery'
>;

export type EndpointOutput = CapacityAccess &
  FrameWriter &
  DeliveryAccess &
  Pick<EndpointWriter, 'flushAll' | 'requestPromptFlush' | 'checkDrain'>;
