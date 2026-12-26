import { Socket } from 'node:net';
import { PassThrough, Writable } from 'node:stream';

import { describe, expect, it } from 'vitest';
import { Capabilities, ErrorCode, Role } from '@typeport/duplex-core';
import { Submission, WriteCompletion } from '@typeport/duplex-transport';
import { ClientStreamDriver, clientStreamAttachment } from '@typeport/duplex-client-driver-stream';
import { StreamDriver } from '@typeport/duplex-transport-stream';

import { ProviderStreamDriver, providerStreamAttachment } from '../src/index.js';

describe('Stream permissions and ownership', () => {
  it('should_freeze_one_role_by_default_and_consume_a_pair_once', () => {
    const input = new PassThrough();
    const output = new PassThrough();
    const client = ClientStreamDriver.adopt(input, output);

    expect(client.transport.driver.capabilities).toBe(Capabilities.CLIENT | Capabilities.PERSISTENT);
    expect(client.transport.driver.writeCompletion).toBe(WriteCompletion.Tracked);
    expect(Reflect.set(client.transport.driver, 'capabilities', Capabilities.ALL)).toBe(false);
    expect(input.listenerCount('data')).toBe(0);
    expect(output.listenerCount('drain')).toBe(0);
    expect(() => ProviderStreamDriver.adopt(input, new PassThrough())).toThrow();
    expect(() => ProviderStreamDriver.adopt(new PassThrough(), output)).toThrow();
    client.dispose();
    client.dispose();
    expect(input.destroyed).toBe(false);
    expect(output.destroyed).toBe(false);

    const provider = ProviderStreamDriver.adopt(input, output);

    expect(provider.transport.driver.capabilities).toBe(Capabilities.PROVIDER | Capabilities.PERSISTENT);
    provider.start();
    expect(input.listenerCount('data')).toBe(1);
    expect(() => provider.start()).toThrow();
    provider.dispose();
    expect(input.listenerCount('data')).toBe(0);
    expect(output.listenerCount('drain')).toBe(0);
  });

  it('should_validate_attachment_identity_and_copy_the_role_set', () => {
    const input = new PassThrough();
    const output = new PassThrough();

    expect(Object.isFrozen(clientStreamAttachment)).toBe(true);
    expect(Object.isFrozen(providerStreamAttachment)).toBe(true);
    for (const extra of [providerStreamAttachment, Object.freeze({ role: Role.Client })]) {
      expect(() =>
        Reflect.apply(ProviderStreamDriver.adopt, ProviderStreamDriver, [
          input,
          output,
          { additionalAttachments: [extra] }
        ])
      ).toThrow();
    }

    const additionalAttachments = [clientStreamAttachment];
    const owner = ProviderStreamDriver.adopt(input, output, { additionalAttachments });

    additionalAttachments.length = 0;
    expect(owner.transport.driver.capabilities).toBe(Capabilities.ALL);
    owner.start();
    expect(input.listenerCount('data')).toBe(1);
    owner.dispose();

    const client = ClientStreamDriver.adopt(input, output, { additionalAttachments: [providerStreamAttachment] });

    expect(client.transport.driver.capabilities).toBe(Capabilities.ALL);
    client.dispose();
  });

  it('should_close_accepted_sockets_and_leave_borrowed_sockets_open', () => {
    const socket = new Socket();

    ProviderStreamDriver.accept(socket, { owned: false }).dispose();
    ProviderStreamDriver.adoptTcp(socket).dispose();
    ClientStreamDriver.adoptTcp(socket).dispose();
    expect(socket.destroyed).toBe(false);
    expect(() => ProviderStreamDriver.accept(socket, { additionalAttachments: [providerStreamAttachment] })).toThrow();
    expect(socket.destroyed).toBe(false);
    ProviderStreamDriver.accept(socket).dispose();
    expect(socket.destroyed).toBe(true);
  });

  it('should_retain_both_borrowed_pipes_until_the_last_write_settles', () => {
    const stdout = new PassThrough();
    let finish!: () => void;
    const stdin = new Writable({
      write(_bytes, _encoding, callback) {
        finish = callback;
      }
    });
    const child = { stdin, stdout };
    const first = StreamDriver.createFromChild(child, [clientStreamAttachment]);

    first.open({ receive() {}, handleDisconnect() {} });
    expect(first.submit(Uint8Array.of(1), 1)).toBe(Submission.PENDING);
    expect(first.submit(Uint8Array.of(2), 2)).toBe(Submission.PENDING);
    first.dispose();
    expect(() => ProviderStreamDriver.adoptChild(child)).toThrow('Stream already in use');
    finish();
    expect(() => ProviderStreamDriver.adopt(stdout, new PassThrough())).toThrow('Stream already in use');
    expect(() => ProviderStreamDriver.adopt(new PassThrough(), stdin)).toThrow('Stream already in use');
    finish();
    ProviderStreamDriver.adoptChild(child).dispose();
    expect(stdin.listenerCount('error')).toBe(0);
    expect(stdin.destroyed).toBe(false);
    expect(stdout.destroyed).toBe(false);
  });

  it.each([false, true])('should_respect_pipe_ownership_on_failure_%s', (owned) => {
    for (const factory of [ClientStreamDriver, ProviderStreamDriver]) {
      const child = { stdin: new PassThrough(), stdout: new PassThrough() };
      const owner = factory.adoptChild(child, { owned });

      owner.start();
      child.stdout.emit('error', new Error('interrupted'));
      expect(owner.transport.endReason).toBe(ErrorCode.ConnectionLoss);
      expect(child.stdin.destroyed).toBe(owned);
      expect(child.stdout.destroyed).toBe(owned);
      owner.dispose();
    }
  });

  it('should_close_owned_sockets_on_framing_failure_and_release_borrowed_sockets', () => {
    for (const owned of [false, true]) {
      const socket = new Socket();
      const owner = ClientStreamDriver.adoptTcp(socket, { owned });

      owner.start();
      socket.emit('data', Buffer.alloc(10, 0x80));
      expect(owner.transport.endReason).toBe(ErrorCode.ConnectionLoss);
      expect(socket.destroyed).toBe(owned);
      socket.destroy();
    }
  });

  it('should_refuse_to_transfer_an_in_use_pipe_or_own_process_stdio', () => {
    const input = new PassThrough();
    const output = new PassThrough();
    const owner = ClientStreamDriver.adopt(input, output);

    expect(() => ProviderStreamDriver.adopt(output, input, { owned: true })).toThrow('Stream already in use');
    owner.dispose();
    expect(input.destroyed).toBe(false);
    expect(output.destroyed).toBe(false);
    for (const factory of [ClientStreamDriver, ProviderStreamDriver]) {
      expect(() => Reflect.apply(factory.adoptStdio, factory, [{ owned: true }])).toThrow();
      expect(() => Reflect.apply(factory.adopt, factory, [input, output, { owned: 'false' }])).toThrow();
      expect(() => Reflect.apply(factory.adoptTcp, factory, [Object.assign(input, { setNoDelay() {} })])).toThrow();
    }
  });

  it('should_bind_standard_io_and_child_pipes_in_both_roles_without_reading', () => {
    const child = { stdin: new PassThrough(), stdout: new PassThrough() };

    for (const factory of [ClientStreamDriver, ProviderStreamDriver]) {
      const owner = factory.adoptChild(child);

      expect(owner.transport.driver.transport).toBe('stdio');
      expect(child.stdout.listenerCount('data')).toBe(0);
      owner.dispose();
      expect(child.stdin.destroyed).toBe(false);
      expect(child.stdout.destroyed).toBe(false);

      const stdio = factory.adoptStdio();

      expect(stdio.transport.driver.transport).toBe('stdio');
      stdio.dispose();
    }
  });
});
