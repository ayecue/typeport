import { describe, expect, expectTypeOf, it, vi } from 'vitest';

import type { BinaryWriter } from '@typeport/typecast-binary';
import { ErrorCode, MessageSegment, Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { BinaryPayloadCodec } from '@typeport/duplex-channel';
import { Bundle, ChannelErrorKind } from '@typeport/duplex-transport';
import {
  NO_LIMIT,
  type EndpointOutput,
  type EndpointRegistration,
  type WritePermit
} from '@typeport/duplex-transport/endpoint';
import { Count } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { CONNECTION, createBatch } from '@typeport/duplex-test-support/harness/channel';
import { createItemFrame } from '../support/channel/calculator.js';
import { createEndpointTransport } from '../support/endpoint.js';
import { CapacityDriver } from '../support/transport/drivers.js';
import { writeItem } from '../support/transport/encoding.js';

describe('synchronous endpoint segments', () => {
  it('should allow custom endpoint outputs without a synchronous segment writer', () => {
    type Writer = EndpointRegistration['writer'];

    expectTypeOf<Omit<Writer, 'tryWriteSegment'>>().toExtend<EndpointOutput>();
    expectTypeOf<Writer>().not.toHaveProperty('revoke');
  });

  it('should isolate retained writers and refuse nested admission without changing the route', () => {
    const { attach, driver } = createEndpointTransport();
    const writer = attach(Role.Provider).writer;
    let retained: BinaryWriter;

    writer.tryWriteSegment(CONNECTION, Bundle.COMMON, 2, NO_LIMIT, (source) => {
      expect(source.minor).toBe(2);
      retained = source;

      return writeItem(source, 1);
    });

    const nested = vi.fn(() => true);

    writer.tryWriteSegment(CONNECTION, Bundle.COMMON, 3, NO_LIMIT, (source) => {
      expect(source).not.toBe(retained);
      expect(source.minor).toBe(3);
      writeItem(source, 2);
      retained.getBytes().fill(0);
      expect(writer.tryWriteSegment(2, Bundle.COMMON, 0, NO_LIMIT, nested)).toBe(false);
      expect(writer.tryBegin(2, Bundle.COMMON, 0, NO_LIMIT)).toBeUndefined();

      return true;
    });
    expect(nested).not.toHaveBeenCalled();
    writer.flushAll();
    expect(driver.take()).toEqual([createBatch(Role.Provider, CONNECTION, createItemFrame(1), createItemFrame(2))]);
  });

  it('should withhold encoding when a capacity probe replaces the endpoint', () => {
    const driver = new CapacityDriver();
    const { attach } = createEndpointTransport(driver);
    const original = attach(Role.Provider);
    const encode = vi.fn(() => true);

    driver.onProbe = () => {
      original.detach();
      attach(Role.Provider);
    };

    expect(original.writer.tryWriteSegment(CONNECTION, Bundle.COMMON, 0, NO_LIMIT, encode)).toBe(false);
    expect(encode).not.toHaveBeenCalled();
    expect(driver.take()).toEqual([]);
  });

  it('should snapshot a keyed bundle and keep the admitted route through capacity reentry', () => {
    const driver = new CapacityDriver();
    const { attach } = createEndpointTransport(driver);
    const writer = attach(Role.Provider).writer;
    const key = vi.fn(() => 7);
    const bundle = {
      get key() {
        return key();
      }
    };
    const encode = (source: BinaryWriter) => writeItem(source, 1);

    driver.onProbe = () => writer.begin(2, Bundle.COMMON, 0, NO_LIMIT).discard();
    expect(writer.tryWriteSegment(CONNECTION, bundle, 0, NO_LIMIT, encode)).toBe(true);
    expect(key).toHaveBeenCalledOnce();
    expect(() => writer.tryWriteSegment(0, bundle, 0, NO_LIMIT, encode)).toThrow(RangeError);
    writer.flushAll();
    expect(driver.take()).toEqual([createBatch(Role.Provider, CONNECTION, createItemFrame(1))]);
  });

  it.each(['encode', 'view', 'verification'])(
    'should preserve a replacement permit after revocation during %s',
    (step) => {
      const { attach, driver, scheduler } = createEndpointTransport();
      const original = attach(Role.Provider);
      let replacement: WritePermit;
      const replace = () => {
        original.detach();
        replacement = attach(Role.Provider).writer.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);
        expect(Object.isFrozen(replacement)).toBe(true);
        replacement.encoder.writeSegment(MessageSegment.ResponseItem, 0, BinaryPayloadCodec.INSTANCE, Count, 2);
      };

      const encode = (source: BinaryWriter) => {
        if (step === 'encode') replace();
        if (step !== 'view') return writeItem(source, 1);

        source.writeByte(FrameKind.ResponseItem);
        source.writeLength(40);
        source.writeRaw(new Uint8Array(40));

        const getBytes = source.getBytes.bind(source);

        source.getBytes = () => {
          replace();

          return getBytes();
        };

        return true;
      };

      const verify = step === 'verification' ? replace : undefined;

      expect(() => original.writer.tryWriteSegment(CONNECTION, Bundle.COMMON, 0, NO_LIMIT, encode, verify)).toThrow(
        expect.objectContaining({ kind: ChannelErrorKind.Unavailable })
      );
      replacement!.commit();
      scheduler.drainDeferred();
      expect(driver.take()).toEqual([createBatch(Role.Provider, CONNECTION, createItemFrame(2))]);
    }
  );

  it('should discard malformed and oversized segments before the next write', () => {
    const { attach, driver } = createEndpointTransport();
    const writer = attach(Role.Provider).writer;
    const write = (encode: (source: BinaryWriter) => boolean, max = NO_LIMIT) =>
      writer.tryWriteSegment(CONNECTION, Bundle.COMMON, 0, max, encode);

    expect(() =>
      write((source) => {
        writeItem(source, 1);

        return writeItem(source, 2);
      })
    ).toThrow(TypeError);
    expect(() =>
      write((source) => {
        writeItem(source, 1);
        source.getBytes()[0] = FrameKind.Fragment;

        return true;
      })
    ).toThrow(TypeError);
    expect(() => write((source) => writeItem(source, 1, 0))).toThrow(
      expect.objectContaining({ code: ErrorCode.Invalid })
    );
    expect(() => write((source) => writeItem(source, 1), 1)).toThrow(
      expect.objectContaining({ code: ErrorCode.Overload })
    );
    expect(write((source) => writeItem(source, 3))).toBe(true);
    writer.flushAll();
    expect(driver.take()).toEqual([createBatch(Role.Provider, CONNECTION, createItemFrame(3))]);
  });
});
