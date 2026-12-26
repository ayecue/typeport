import { FrameKind, type HandshakeControl, type OpenControl } from '@typeport/duplex-channel/endpoint';

/** Retains the last Open that arrived after a Close, until the work received before the Close is done. */
export class DeferredOpen {
  #open: OpenControl | undefined;

  store(control: HandshakeControl): void {
    if (control.kind !== FrameKind.Open) return;
    this.#open = control;
  }

  take(): OpenControl | undefined {
    const open = this.#open;

    this.#open = undefined;

    return open;
  }

  clear(): void {
    this.#open = undefined;
  }
}
