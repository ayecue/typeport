import { ErrorCode, type Role } from '@typeport/duplex-core';
import type { Transport } from '@typeport/duplex-transport';
import { RelayRegistration, type RelayTarget, type RelayListener } from '@typeport/duplex-transport/relay';
import { Bundle } from '@typeport/duplex-strategy';

import { RelayPort } from './port.js';
import { RelayShutdown } from './shutdown.js';

export interface Relay {
  readonly port: MessagePort;
  close(reason: ErrorCode): void;
}

export const Relay = {
  attach(transport: Transport, channelId: number, localRole: Role, bundle: Bundle = Bundle.COMMON): Relay {
    const registration = new RelayRegistration(transport, channelId, localRole, bundle);
    let route: RelayRoute;

    try {
      route = new RelayRoute(registration);
    } catch (error) {
      registration.detach();
      throw error;
    }

    try {
      registration.start(route);
    } catch (error) {
      route.disconnect(ErrorCode.ClosedChannel);
      route.port.close();
      throw error;
    }

    return Object.freeze({ port: route.port, close: (reason: ErrorCode) => route.close(reason) });
  }
};

class RelayRoute implements RelayListener {
  readonly #registration: RelayRegistration;
  readonly #port: RelayPort;
  readonly #shutdown: RelayShutdown;
  #forwarding = false;

  constructor(registration: RelayRegistration) {
    this.#registration = registration;
    this.#port = new RelayPort(
      (bytes) => this.#forward(bytes),
      (reason) => this.close(reason)
    );
    this.#shutdown = new RelayShutdown(registration, this.#port);
  }

  get port(): MessagePort {
    return this.#port.remote;
  }

  activate(): void {
    this.#port.open();
  }

  updateTarget(target: RelayTarget | undefined): void {
    this.#shutdown.updateTarget(target);
  }

  receive(bytes: Uint8Array, acknowledge: () => void): void {
    if (this.#shutdown.isClosing) return acknowledge();
    this.#port.send(bytes, acknowledge);
  }

  #forward(bytes: Uint8Array): void {
    if (this.#shutdown.isClosing) return;
    if (this.#forwarding) return this.close(ErrorCode.Overload);
    this.#forwarding = true;
    try {
      this.#registration.forward(bytes);
    } catch {
      this.#forwarding = false;
      this.close(ErrorCode.MalformedMessage);
    }
  }

  completeWrite(): void {
    this.#forwarding = false;
    if (this.#shutdown.isClosing) return this.#shutdown.finish();
    this.#port.acknowledge();
  }

  close(reason: ErrorCode): void {
    this.#shutdown.request(reason, this.#forwarding);
  }

  disconnect(reason: ErrorCode): void {
    this.#shutdown.disconnect(reason);
  }
}
