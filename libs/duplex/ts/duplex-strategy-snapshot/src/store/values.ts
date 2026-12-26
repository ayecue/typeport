import type { Offer, Selection } from '@typeport/duplex-strategy';
import type { SnapshotLimits, SnapshotOptions } from '../limits.js';
import type { DeliveryPolicy, StorableProposal } from '../policy.js';
import type { SnapshotStats } from '../stats.js';
import { Binding } from './binding.js';
import { Slot } from './slot.js';

/** The pending values in the order in which their keys were first offered. */
export class Store {
  readonly #bindings = new Map<symbol, Binding>();
  readonly #slots = new Set<Slot>();
  readonly #limits: SnapshotLimits;
  #bytes = 0;
  #expired = 0;
  #invalidated = 0;
  #replaced = 0;
  #committed = 0;
  #deadline = Infinity;
  #ready = false;

  constructor(limits: SnapshotLimits) {
    this.#limits = limits;
  }

  get pendingBytes(): number {
    return this.#bytes;
  }

  get deadline(): number {
    return this.#deadline;
  }

  get isReady(): boolean {
    return this.#ready;
  }

  getStats(): SnapshotStats {
    return {
      pendingBytes: this.#bytes,
      pendingKeys: this.#slots.size,
      replaced: this.#replaced,
      invalidated: this.#invalidated,
      expired: this.#expired,
      committed: this.#committed
    };
  }

  hasBinding(id: symbol): boolean {
    return this.#bindings.has(id);
  }

  addBinding(id: symbol, options: SnapshotOptions): void {
    this.#bindings.set(id, new Binding(options));
  }

  offer(offer: Offer, propose: DeliveryPolicy): void {
    const { key, now, bytes, binding: id } = offer;
    const binding = this.#bindings.get(id)!;
    const slot = binding.slots.get(key);
    const revision = slot?.handle;
    const result = propose(binding.describe(offer, slot));
    const { kind } = result;

    if (kind === 'refuse') offer.reject();

    // Read policy getters before validation so they cannot re-enter during commit.
    const proposal: StorableProposal =
      kind === 'insert'
        ? { kind, expires: result.expires, deadline: result.deadline }
        : { kind, expires: result.expires, handle: result.handle };
    const validate = () => {
      if (
        this.#bindings.get(id) !== binding ||
        binding.slots.get(key) !== slot ||
        slot?.handle !== revision ||
        !binding.acceptsProposal(proposal, slot, now)
      )
        throw new Error('Invalid snapshot proposal');
      if (binding.hasRoom(slot, bytes) && this.#hasRoom(slot, bytes)) return;
      offer.reject();
    };

    validate();

    offer.store((handle) => {
      // Either capacity check can change this key or consume the remaining space.
      validate();
      this.#store({ key, bytes, handle }, binding, slot, proposal);
    }, revision);
  }

  #hasRoom(slot: Slot | undefined, bytes: number): boolean {
    return (
      this.#bytes + bytes - (slot?.bytes ?? 0) <= this.#limits.bytes &&
      (slot !== undefined || this.#slots.size < this.#limits.keys)
    );
  }

  #store(
    pending: Pick<Slot, 'key' | 'bytes' | 'handle'>,
    binding: Binding,
    current: Slot | undefined,
    proposal: StorableProposal
  ): void {
    const { key, bytes, handle } = pending;
    const { expires } = proposal;
    const deadline = binding.getProposedDeadline(proposal);
    const growth = bytes - (current?.bytes ?? 0);

    if (current) {
      current.replace(handle, bytes, expires);
      this.#replaced++;
    } else {
      const slot = new Slot(binding, key, handle, bytes, expires);

      binding.slots.set(key, slot);
      this.#slots.add(slot);
      binding.deadline = deadline;
    }

    binding.bytes += growth;
    this.#bytes += growth;
    this.#deadline = Math.min(this.#deadline, expires, binding.deadline);
  }

  advance(now: number, discard: (id: symbol) => void): void {
    if (this.#deadline > now) return;
    for (const slot of this.#slots) {
      if (slot.expires <= now) {
        discard(slot.handle);
        this.#remove(slot);
        this.#expired++;
      } else if (slot.binding.deadline <= now) slot.binding.markEligible();
    }

    this.#refresh();
  }

  flush(id: symbol): void {
    this.#bindings.get(id)!.markEligible();
    this.#refresh();
  }

  invalidate(id: symbol, key: number): symbol | undefined {
    const slot = this.#bindings.get(id)?.slots.get(key);

    if (!slot) return undefined;
    this.#remove(slot);
    this.#invalidated++;
    this.#refresh();

    return slot.handle;
  }

  release(id: symbol): void {
    const binding = this.#bindings.get(id);

    if (!binding) return;
    for (const slot of binding.slots.values()) {
      this.#remove(slot);
      this.#invalidated++;
    }

    this.#bindings.delete(id);
    this.#refresh();
  }

  select(include: (id: symbol) => Selection): void {
    let changed = false;

    for (const slot of this.#slots) {
      if (!slot.eligible) continue;

      const result = include(slot.handle);

      if (result === 'full') break;
      if (result === 'blocked') continue;
      this.#remove(slot);
      this.#committed++;
      changed = true;
    }

    if (!changed) return;
    this.#refresh();
  }

  #remove(slot: Slot): void {
    this.#slots.delete(slot);
    this.#bytes -= slot.bytes;

    const binding = slot.binding;

    binding.bytes -= slot.bytes;
    binding.slots.delete(slot.key);
    if (binding.slots.size) return;
    binding.deadline = Infinity;
  }

  #refresh(): void {
    this.#deadline = Infinity;
    this.#ready = false;
    for (const slot of this.#slots) {
      this.#ready ||= slot.eligible;
      this.#deadline = Math.min(this.#deadline, slot.expires, slot.binding.deadline);
    }
  }
}
