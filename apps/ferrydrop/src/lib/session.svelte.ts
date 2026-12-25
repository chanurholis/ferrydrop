import { useLanguage } from "./i18n.svelte";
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

  readonly busy = $derived(
    this.activity.some(
      (entry) =>
        entry.kind === "transfer" &&
        (entry.transfer.state === "running" || entry.transfer.state === "waiting"),
    ),
  );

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

  hasArrived(transfer: string): boolean {
    return this.activity.some(
      (entry) =>
        entry.kind === "transfer" && entry.id === transfer && entry.transfer.state === "done",
    );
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
    if (entry?.kind === "transfer") {
      entry.transfer = transfer;
    } else {
      this.#add({ kind: "transfer", id: transfer.id, transfer });
    }
  }

  #add(entry: Activity): void {
    this.activity = [entry, ...this.activity].slice(0, MAX_ACTIVITY);
  }
}
