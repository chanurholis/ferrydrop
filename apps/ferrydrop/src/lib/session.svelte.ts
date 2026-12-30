import { useLanguage } from "./i18n.svelte";
import { isActive } from "./transfer";
import type {
  CoreEvent,
  Device,
  Link,
  Offer,
  Overview,
  Sender,
  SharingEnd,
  Transfer,
  Trust,
  TrustedDevice,
} from "./types";

export type Activity =
  | { kind: "transfer"; id: string; transfer: Transfer }
  | { kind: "message"; id: string; sender: Sender; trust: Trust; text: string };

/** Older entries are removed, so that the window stays fast. */
const MAX_ACTIVITY = 100;

/** What the window shows. It only changes when `ferrydrop-core` reports something. */
export class Session {
  overview = $state<Overview | null>(null);
  devices = $state<Device[]>([]);
  offers = $state<Offer[]>([]);
  trusted = $state<TrustedDevice[]>([]);
  /** Transfers and messages, newest first. */
  activity = $state<Activity[]>([]);

  /** The links to the page for browsers, while it is open. */
  links = $state<Link[]>([]);
  /** Why the page for browsers was closed the last time. */
  sharingEnd = $state<SharingEnd | null>(null);

  /** How many entries came from other devices since the user last looked at them. */
  unseen = $state(0);
  /** The transfer that last changed its state, for screen readers. */
  changed = $state<Transfer | null>(null);

  readonly busy = $derived(
    this.activity.some((entry) => entry.kind === "transfer" && isActive(entry.transfer)),
  );

  /** The device that each transfer of this window goes to. */
  #receivers = $state<Record<string, string>>({});
  #messages = 0;

  start(overview: Overview): void {
    useLanguage(overview.language);
    this.overview = overview;
    this.devices = overview.devices;
    this.trusted = overview.trusted;
    this.offers = [];
  }

  handle(event: CoreEvent): void {
    switch (event.event) {
      case "devices":
        this.devices = event.devices;
        break;
      case "offer":
        this.offers.push(event.offer);
        break;
      case "offer_withdrawn":
        this.removeOffer(event.id);
        break;
      case "message":
        this.#messages += 1;
        this.#add({
          kind: "message",
          id: `message-${this.#messages}`,
          sender: event.sender,
          trust: event.trust,
          text: event.text,
        });
        break;
      case "transfer":
        this.#update(event.transfer);
        break;
      case "sharing_ended":
        this.links = [];
        this.sharingEnd = event.reason;
        break;
    }
  }

  transfer(id: string): Transfer | null {
    const entry = this.activity.find((entry) => entry.id === id);
    return entry?.kind === "transfer" ? entry.transfer : null;
  }

  /** Remembers where a transfer goes, because the transfer itself only knows a name. */
  sentTo(device: string, transfer: string): void {
    this.#receivers[transfer] = device;
  }

  /** Returns the newest transfer from this window to a device. */
  latestTo(device: string): Transfer | null {
    const entry = this.activity.find(({ id }) => this.#receivers[id] === device);
    return entry?.kind === "transfer" ? entry.transfer : null;
  }

  /** Forgets where finished transfers went, so that old results do not stay beside a device. */
  forgetResults(): void {
    for (const id of Object.keys(this.#receivers)) {
      const transfer = this.transfer(id);
      if (!transfer || !isActive(transfer)) {
        delete this.#receivers[id];
      }
    }
  }

  /** Removes everything that has ended from the list. The files stay where they are. */
  clearActivity(): void {
    this.activity = this.activity.filter(
      (entry) => entry.kind === "transfer" && isActive(entry.transfer),
    );
    this.unseen = 0;
  }

  sharingStarted(links: Link[]): void {
    this.links = links;
    this.sharingEnd = null;
  }

  removeOffer(id: string): void {
    this.offers = this.offers.filter((offer) => offer.id !== id);
  }

  #update(transfer: Transfer): void {
    const entry = this.activity.find(({ id }) => id === transfer.id);
    const previous = entry?.kind === "transfer" ? entry.transfer.state : null;
    if (entry?.kind === "transfer") {
      entry.transfer = transfer;
    } else {
      this.#add({ kind: "transfer", id: transfer.id, transfer });
    }
    if (previous !== transfer.state) {
      this.changed = transfer;
    }
  }

  #add(entry: Activity): void {
    if (entry.kind === "message" || entry.transfer.direction === "receive") {
      this.unseen += 1;
    }
    this.activity = [entry, ...this.activity].slice(0, MAX_ACTIVITY);
  }
}
