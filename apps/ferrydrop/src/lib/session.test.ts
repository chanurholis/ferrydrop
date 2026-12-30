import { beforeEach, describe, expect, test } from "vitest";

import { Session } from "./session.svelte";
import type { Offer, Transfer } from "./types";

const offer: Offer = {
  id: "offer",
  sender: { name: "Phone", id: null, address: "192.168.1.20" },
  trust: "unknown",
  files: [{ name: "a.txt", size: 5 }],
  total_bytes: 5,
};

const transfer: Transfer = {
  id: "transfer",
  direction: "send",
  peer: "Phone",
  state: "waiting",
  is_text: false,
  files_total: 1,
  files_done: 0,
  bytes_total: 5,
  bytes_done: 0,
  bytes_per_second: 0,
  saved: [],
  error: null,
};

describe("Session", () => {
  let session: Session;

  beforeEach(() => {
    session = new Session();
  });

  test("shows an offer until the sender takes it back", () => {
    session.handle({ event: "offer", offer });
    expect(session.offers).toHaveLength(1);

    session.handle({ event: "offer_withdrawn", id: "offer" });
    expect(session.offers).toHaveLength(0);
  });

  test("updates a transfer instead of adding it again", () => {
    session.handle({ event: "transfer", transfer });
    session.handle({ event: "transfer", transfer: { ...transfer, state: "done", files_done: 1 } });

    expect(session.activity).toHaveLength(1);
    expect(session.activity[0]).toMatchObject({ transfer: { state: "done", files_done: 1 } });
  });

  test("finds a transfer by its id", () => {
    session.handle({ event: "transfer", transfer });
    session.handle({ event: "message", sender: offer.sender, trust: "unknown", text: "hello" });

    expect(session.transfer("transfer")?.state).toBe("waiting");
    expect(session.transfer("other")).toBeNull();
    expect(session.transfer("message-1")).toBeNull();
  });

  test("shows the newest transfer to a device until the user starts something new", () => {
    session.handle({ event: "transfer", transfer: { ...transfer, state: "done" } });
    session.handle({ event: "transfer", transfer: { ...transfer, id: "second" } });
    session.sentTo("phone", "transfer");
    session.sentTo("phone", "second");
    expect(session.latestTo("phone")?.id).toBe("second");
    expect(session.latestTo("laptop")).toBeNull();

    session.forgetResults();
    expect(session.latestTo("phone")?.id).toBe("second");

    session.handle({ event: "transfer", transfer: { ...transfer, id: "second", state: "done" } });
    session.forgetResults();
    expect(session.latestTo("phone")).toBeNull();
  });

  test("only counts what other devices sent", () => {
    session.handle({ event: "transfer", transfer });
    expect(session.unseen).toBe(0);

    session.handle({ event: "message", sender: offer.sender, trust: "unknown", text: "hello" });
    session.handle({
      event: "transfer",
      transfer: { ...transfer, id: "photo", direction: "receive", state: "running" },
    });
    session.handle({
      event: "transfer",
      transfer: { ...transfer, id: "photo", direction: "receive", state: "done" },
    });
    expect(session.unseen).toBe(2);
  });

  test("keeps running transfers when the list is cleared", () => {
    session.handle({ event: "transfer", transfer });
    session.handle({ event: "transfer", transfer: { ...transfer, id: "old", state: "failed" } });
    session.handle({ event: "message", sender: offer.sender, trust: "unknown", text: "hello" });

    session.clearActivity();

    expect(session.activity.map(({ id }) => id)).toEqual(["transfer"]);
  });

  test("tells screen readers about a new state, but not about every byte", () => {
    session.handle({ event: "transfer", transfer: { ...transfer, state: "running" } });
    const first = session.changed;
    session.handle({
      event: "transfer",
      transfer: { ...transfer, state: "running", bytes_done: 3 },
    });
    expect(session.changed).toBe(first);

    session.handle({ event: "transfer", transfer: { ...transfer, state: "done" } });
    expect(session.changed?.state).toBe("done");
  });

  test("is busy until every transfer has ended", () => {
    expect(session.busy).toBe(false);

    session.handle({ event: "transfer", transfer });
    expect(session.busy).toBe(true);

    session.handle({ event: "transfer", transfer: { ...transfer, state: "cancelled" } });
    expect(session.busy).toBe(false);
  });

  test("remembers why the page for browsers was closed", () => {
    session.sharingStarted([{ url: "http://192.168.1.10:53318/abc", qr_code: "<svg/>" }]);
    expect(session.links).toHaveLength(1);

    session.handle({ event: "sharing_ended", reason: "unused" });
    expect(session.links).toHaveLength(0);
    expect(session.sharingEnd).toBe("unused");
  });

  test("shows the newest message first and forgets old ones", () => {
    for (let count = 1; count <= 150; count += 1) {
      session.handle({
        event: "message",
        sender: offer.sender,
        trust: "unknown",
        text: `Text ${count}`,
      });
    }

    expect(session.activity).toHaveLength(100);
    expect(session.activity[0]).toMatchObject({ sender: { name: "Phone" }, text: "Text 150" });
  });
});
