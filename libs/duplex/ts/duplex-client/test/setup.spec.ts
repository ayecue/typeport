import { Role } from '@typeport/duplex-core';
import { describe, expect, it } from 'vitest';

import { Tracking, TrackingPeer } from '@typeport/duplex-test-support/fixtures/tracking.client';
import { ClientSetup } from '../src/setup.js';
import { Access, AccessPeer } from '@typeport/duplex-test-support/fixtures/open.client';

describe('ClientSetup.validate', () => {
  it('should reject provider handshake handlers and migrations with specific errors', () => {
    expect(() =>
      ClientSetup.validate(Tracking, TrackingPeer.Observer, { handshakeHandlers: {} } as never)
    ).toThrowError(new TypeError('client channels do not accept provider handshake handlers'));
    expect(() => ClientSetup.validate(Tracking, TrackingPeer.Observer, { migrations: [] } as never)).toThrowError(
      new TypeError('client channels do not accept protocol migrations')
    );
    expect(() =>
      ClientSetup.validate(Tracking, TrackingPeer.Observer, { handshakeHandlers: {}, migrations: [] } as never)
    ).toThrowError(new TypeError('client channels do not accept provider handshake handlers'));
  });

  it('should require an open payload for open handshakes but allow null and false values', () => {
    expect(() => ClientSetup.validate(Access, AccessPeer.Member, undefined)).toThrowError(
      new TypeError('protocol "open" requires a handshake payload')
    );
    expect(() => ClientSetup.validate(Access, AccessPeer.Member, { open: undefined } as never)).toThrowError(
      new TypeError('protocol "open" requires a handshake payload')
    );

    expect(ClientSetup.validate(Access, AccessPeer.Member, { open: null })).toBeNull();
    expect(ClientSetup.validate(Access, AccessPeer.Member, { open: false })).toBe(false);
    expect(ClientSetup.validate(Access, AccessPeer.Member, { open: true })).toBe(true);
  });

  it('should reject even null or false open values for protocols without open', () => {
    expect(ClientSetup.validate(Tracking, TrackingPeer.Observer, undefined)).toBeUndefined();
    expect(ClientSetup.validate(Tracking, TrackingPeer.Observer, {})).toBeUndefined();

    expect(() => ClientSetup.validate(Tracking, TrackingPeer.Observer, { open: null } as never)).toThrowError(
      new TypeError('protocol "tracking" does not declare a handshake payload')
    );
    expect(() => ClientSetup.validate(Tracking, TrackingPeer.Observer, { open: false } as never)).toThrowError(
      new TypeError('protocol "tracking" does not declare a handshake payload')
    );
  });

  it('should require the client peer and check open before peer', () => {
    expect(() => ClientSetup.validate(Tracking, TrackingPeer.Tracker, undefined)).toThrowError(
      new TypeError('client channels require the client peer of "tracking"')
    );
    expect(() => ClientSetup.validate(Access, AccessPeer.Service, { open: true })).toThrowError(
      new TypeError('client channels require the client peer of "open"')
    );
    expect(() => ClientSetup.validate(Access, AccessPeer.Service, undefined)).toThrowError(
      new TypeError('protocol "open" requires a handshake payload')
    );
    expect(Role.Client).toBe(AccessPeer.Member);
  });
});
