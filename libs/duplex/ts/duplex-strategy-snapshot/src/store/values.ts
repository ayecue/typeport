import { type DeliverySubmission, Selection } from '@typeport/duplex-strategy';
import type { SnapshotLimits, SnapshotOptions } from '../limits.js';
import { ProposalKind, type DeliveryPolicy, type StorableProposal } from '../policy.js';
import type { SnapshotStats } from '../stats.js';
import { Binding } from './binding.js';
import { DeadlineIndex } from './deadlines.js';
import { Slot } from './slot.js';

/** The next values in the order in which their keys were first submitted. */
export class Store {
  readonly #bindings = new Map<symbol, Binding>();
  readonly #slots = new Set<Slot>();
  readonly #limits: SnapshotLimits;
  #lastPosition = 0;
  #bytes = 0;
  #expired = 0;
  #invalidated = 0;
  #replaced = 0;
  #committed = 0;
  #deadline = Infinity;
  #deadlines: DeadlineIndex | undefined;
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

  submit(submission: DeliverySubmission, propose: DeliveryPolicy): void {
    const { key, now, bytes, binding: id } = submission;
    const binding = this.#bindings.get(id)!;
    const slot = binding.slots.get(key);
    const revision = slot?.handle;
    const result = propose(binding.describe(submission, slot));
    const { kind } = result;

    if (kind === ProposalKind.Refuse) submission.reject();

    // Read policy getters before validation so they cannot re-enter during commit.
    const proposal: StorableProposal =
      kind === ProposalKind.Insert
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
      if (binding.fitsLimits(slot, bytes) && this.#fitsLimits(slot, bytes)) return;
      submission.reject();
    };

    validate();

    submission.store((handle) => {
      // Either capacity check can change this key or consume the remaining space.
      validate();
      this.#store({ key, bytes, handle }, binding, slot, proposal);
    }, revision);
  }

  #fitsLimits(slot: Slot | undefined, bytes: number): boolean {
    return (
      this.#bytes + bytes - (slot?.bytes ?? 0) <= this.#limits.bytes &&
      (slot !== undefined || this.#slots.size < this.#limits.keys)
    );
  }

  #store(
    next: Pick<Slot, 'key' | 'bytes' | 'handle'>,
    binding: Binding,
    current: Slot | undefined,
    proposal: StorableProposal
  ): void {
    const { key, bytes, handle } = next;
    const { expires } = proposal;
    const deadline = binding.getProposedDeadline(proposal);
    const growth = bytes - (current?.bytes ?? 0);

    if (current) {
      current.replace(handle, bytes, expires);
      this.#deadlines?.update(current.leaf, current.deadline);
      this.#replaced++;
    } else {
      const slot = new Slot(binding, ++this.#lastPosition, key, handle, bytes, expires);

      binding.slots.set(key, slot);
      this.#slots.add(slot);
      binding.deadline = deadline;
      if (this.#deadlines && !this.#deadlines.insert(slot)) this.#deadlines = undefined;
    }

    binding.bytes += growth;
    this.#bytes += growth;
    this.#deadline = Math.min(this.#deadline, expires, binding.deadline);
  }

  advance(now: number, discard: (id: symbol) => void): void {
    if (this.#deadline > now) return;

    const last = this.#lastPosition;

    this.#deadlines = undefined;
    try {
      for (const slot of this.#slots) {
        if (slot.position > last) break;
        if (slot.visiting) continue;
        if (slot.expires <= now) this.#expire(slot, discard);
        else if (slot.binding.deadline <= now) slot.binding.markEligible();
      }
    } finally {
      this.#refresh();
    }
  }

  #expire(slot: Slot, discard: (id: symbol) => void): void {
    const handle = slot.handle;

    slot.visit(discard);
    if (!this.#isCurrent(slot, handle)) return;
    this.#remove(slot);
    this.#expired++;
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
    const last = this.#lastPosition;
    let count = 0;
    let changed = false;

    try {
      for (const slot of this.#slots) {
        if (slot.position > last) break;
        if (!slot.eligible || slot.visiting) continue;

        const handle = slot.handle;
        const result = slot.visit(include);

        if (!this.#isCurrent(slot, handle)) changed = true;
        else if (result === Selection.Accepted) {
          this.#remove(slot);
          this.#deadlines?.removeEligible(slot);
          this.#committed++;
          count++;
        }

        if (result === Selection.Full) break;
      }
    } catch (error) {
      this.#refresh();
      throw error;
    }

    if (changed) return this.#refresh();
    if (!count) return;
    // Competing ordered traffic can limit every selection to one frame.
    // Full batches need no index, and selection always follows key order.
    if (!this.#slots.size || (!this.#deadlines && count > 1)) return this.#refresh();
    this.#deadlines ??= new DeadlineIndex(this.#slots);
    this.#ready = this.#deadlines.isReady;
    this.#deadline = this.#deadlines.earliest;
  }

  #isCurrent(slot: Slot, handle: symbol): boolean {
    return slot.handle === handle && this.#slots.has(slot);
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
    this.#deadlines = undefined;
    this.#deadline = Infinity;
    this.#ready = false;
    for (const slot of this.#slots) {
      this.#ready ||= slot.eligible;
      this.#deadline = Math.min(this.#deadline, slot.deadline);
    }
  }
}
