import { SampleState } from '@typeport/duplex-transport/observation';
import { ErrorCode } from '@typeport/duplex-core';
import { FailureCategory } from '@typeport/duplex-transport';
import { describe, expect, it } from 'vitest';

import { createGauges, createTransportMetricsProbe } from './support/state.js';

describe('TransportMetricsState and reader', () => {
  it.each([
    [false, false],
    [true, false],
    [false, true],
    [true, true]
  ])('should gate completed and failure counters on tracksCompletion=%s and reportsFailures=%s', (tracks, reports) => {
    const { state, reader } = createTransportMetricsProbe({
      tracksCompletion: tracks,
      reportsSubmissionFailures: reports
    });

    state.recordCompletion();
    state.recordCompletion();
    state.recordSubmissionFailure();

    expect(reader.read()).toMatchObject({
      recordsCompleted: tracks ? 2 : undefined,
      submissionFailures: reports ? 1 : undefined
    });
  });

  it('should count non positive byte deltas as records without changing byte totals', () => {
    const { state, reader } = createTransportMetricsProbe();

    state.recordReceival(100);
    state.recordReceival(0);
    state.recordReceival(-50);
    state.recordSubmit(80);
    state.recordSubmit(0);
    state.recordSubmit(-20);

    expect(reader.read()).toMatchObject({
      recordsReceived: 3,
      bytesReceived: 100,
      recordsSubmitted: 3,
      bytesSubmitted: 80,
      isSaturated: false
    });
  });

  it('should saturate byte totals at max safe integer including exact fill and clamp overflow', () => {
    const max = Number.MAX_SAFE_INTEGER;
    const { state, reader } = createTransportMetricsProbe();

    state.recordReceival(max - 50);
    expect(reader.read()).toMatchObject({ bytesReceived: max - 50, isSaturated: false });

    state.recordReceival(50);
    expect(reader.read()).toMatchObject({ bytesReceived: max, recordsReceived: 2, isSaturated: true });

    state.recordReceival(10);
    state.recordSubmit(max + 100);

    expect(reader.read()).toMatchObject({
      bytesReceived: max,
      recordsReceived: 3,
      bytesSubmitted: max,
      recordsSubmitted: 1,
      isSaturated: true
    });
  });

  it('should report driver bytes even when detached and freeze driver observation once ending', () => {
    const { state, reader, setReachable, deref, readGauges } = createTransportMetricsProbe();

    state.observeDriverBytes(0);
    expect(reader.read().driverBytesLastObserved).toBe(0);

    state.observeDriverBytes(4096);
    setReachable(false);

    expect(reader.read()).toMatchObject({
      state: SampleState.Detached,
      driverBytesLastObserved: 4096,
      orderedBytes: undefined,
      attachedChannels: undefined
    });

    deref.mockClear();
    readGauges.mockClear();
    state.beginEnd(
      ErrorCode.ConnectionLoss,
      FailureCategory.Read,
      createGauges({ orderedBytes: 777, attachedChannels: 1 })
    );
    state.observeDriverBytes(9999);

    expect(state.state).toBe(SampleState.EndTransition);

    const ending = reader.read();

    expect(ending).toMatchObject({
      state: SampleState.EndTransition,
      gaugesAtTeardownStart: true,
      driverBytesLastObserved: 4096,
      orderedBytes: 777,
      attachedChannels: 1,
      endReason: ErrorCode.ConnectionLoss,
      failureCategory: FailureCategory.Read
    });

    state.finishEnd();
    state.observeDriverBytes(12345);

    expect(state.state).toBe(SampleState.End);
    expect(reader.read()).toEqual({ ...ending, state: SampleState.End });
    expect(deref).not.toHaveBeenCalled();
    expect(readGauges).not.toHaveBeenCalled();
  });

  it('should count a pending write record once at write failure only when enabled', () => {
    const fullProbe = createTransportMetricsProbe({ tracksCompletion: true, reportsSubmissionFailures: true });
    const pendingWrite = createGauges({ submittedRecordPending: true });

    fullProbe.state.beginEnd(ErrorCode.ConnectionLoss, FailureCategory.Write, pendingWrite);
    fullProbe.state.beginEnd(ErrorCode.ConnectionLoss, FailureCategory.Write, pendingWrite);

    expect(fullProbe.reader.read().submissionFailures).toBe(1);

    const partialProbe = createTransportMetricsProbe({ reportsSubmissionFailures: false });

    partialProbe.state.beginEnd(ErrorCode.ConnectionLoss, FailureCategory.Write, pendingWrite);
    expect(partialProbe.reader.read().submissionFailures).toBeUndefined();
  });

  it.each([
    [FailureCategory.Write, true, 1],
    [FailureCategory.Write, false, 0],
    [FailureCategory.Read, true, 0],
    [FailureCategory.Flush, true, 0],
    [FailureCategory.Framing, true, 0],
    [FailureCategory.Security, true, 0],
    [undefined, true, 0]
  ] as const)(
    'should apply write pending rule for category %s and pending %s with %s expectedFailures',
    (category, submittedRecordPending, expectedFailures) => {
      const { state, reader } = createTransportMetricsProbe();

      state.beginEnd(
        ErrorCode.Panic,
        category as FailureCategory | undefined,
        createGauges({ submittedRecordPending })
      );

      expect(reader.read().submissionFailures).toBe(expectedFailures);
    }
  );

  it('should continue non terminal counters while ending and stop all of them after finish end', () => {
    const { state, reader } = createTransportMetricsProbe();
    const gauges = createGauges();

    state.recordInvalidBatch();
    state.recordMalformedSlice();
    state.recordUnroutedSlice();
    state.recordCapacityRequest();
    state.recordReadPause();

    expect(reader.read()).toMatchObject({
      invalidBatches: 1,
      malformedSlices: 1,
      unroutedSlices: 1,
      capacityRequests: 1,
      readPauses: 1
    });

    state.finishEnd();
    expect(state.state).toBe(SampleState.Live);

    state.beginEnd(ErrorCode.Busy, FailureCategory.Flush, gauges);
    state.recordReceival(10);
    state.recordSubmit(20);
    state.recordCompletion();
    state.recordSubmissionFailure();
    state.recordInvalidBatch();
    state.recordMalformedSlice();
    state.recordUnroutedSlice();
    state.recordCapacityRequest();
    state.recordReadPause();

    const ending = reader.read();

    expect(ending).toMatchObject({
      state: SampleState.EndTransition,
      recordsReceived: 1,
      bytesReceived: 10,
      recordsSubmitted: 1,
      bytesSubmitted: 20,
      recordsCompleted: 1,
      submissionFailures: 1,
      invalidBatches: 2,
      malformedSlices: 2,
      unroutedSlices: 2,
      capacityRequests: 2,
      readPauses: 2
    });

    state.finishEnd();

    state.recordReceival(10);
    state.recordSubmit(20);
    state.recordCompletion();
    state.recordSubmissionFailure();
    state.recordInvalidBatch();
    state.recordMalformedSlice();
    state.recordUnroutedSlice();
    state.recordCapacityRequest();
    state.recordReadPause();

    expect(reader.read()).toEqual({ ...ending, state: SampleState.End });
    expect(state.state).toBe(SampleState.End);
  });

  it('should recover from detached samples back to live gauge samples', () => {
    const { state, reader, setReachable, setGauges } = createTransportMetricsProbe();

    setReachable(false);
    expect(reader.read().state).toBe(SampleState.Detached);

    state.recordReceival(15);
    setGauges(createGauges({ attachedChannels: 9 }));
    setReachable(true);

    expect(reader.read()).toMatchObject({
      state: SampleState.Live,
      gaugesAtTeardownStart: false,
      recordsReceived: 1,
      bytesReceived: 15,
      attachedChannels: 9,
      endReason: undefined
    });
  });
});
