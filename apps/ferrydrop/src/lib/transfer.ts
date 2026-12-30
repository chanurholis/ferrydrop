import { formatBytes, formatPercent, formatSeconds, secondsLeft } from "./format";
import { countFiles, explain, t } from "./i18n.svelte";
import type { Transfer } from "./types";

/** Whether a transfer can still be cancelled. */
export function isActive({ state }: Transfer): boolean {
  return state === "running" || state === "waiting";
}

/** Whether the other device refused a transfer because of its PIN. */
export function needsPin({ state, error }: Transfer): boolean {
  return state === "failed" && (error?.kind === "pin_needed" || error?.kind === "wrong_pin");
}

/** Says what is sent, and to whom. */
export function describe(transfer: Transfer): string {
  return t(transfer.direction === "send" ? "transfer.send" : "transfer.receive", {
    content: transfer.is_text ? t("text") : countFiles(transfer.files_total),
    name: transfer.peer,
  });
}

/** Says how a transfer is going. */
export function describeState(transfer: Transfer): string {
  switch (transfer.state) {
    case "waiting":
      return t("state.waiting");
    case "running":
      return t("state.running");
    case "done":
      return t(transfer.direction === "send" ? "state.done.send" : "state.done.receive");
    case "refused":
      return t("state.refused");
    case "cancelled":
      return t("state.cancelled");
    case "failed":
      return t("state.failed", { reason: transfer.error ? explain(transfer.error) : "" });
  }
}

/** Returns the part that has arrived, between 0 and 1. */
export function share(transfer: Transfer): number {
  return transfer.bytes_total === 0 ? 0 : transfer.bytes_done / transfer.bytes_total;
}

/** Returns a short text such as "45% · 12 MB/s · 8 seconds left". */
export function describeProgress(transfer: Transfer): string {
  const seconds = secondsLeft(transfer);
  return [
    formatPercent(share(transfer)),
    t("speed", { speed: formatBytes(transfer.bytes_per_second) }),
    ...(seconds === null ? [] : [t("timeLeft", { time: formatSeconds(seconds) })]),
  ].join(" · ");
}
