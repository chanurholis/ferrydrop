<script lang="ts">
  import { formatBytes, formatSeconds, secondsLeft } from "./format";
  import { countFiles, explain, t } from "./i18n.svelte";
  import type { Transfer } from "./types";

  interface Props {
    transfer: Transfer;
    cancel: (id: string) => Promise<unknown>;
    showFile: (path: string) => Promise<unknown>;
  }

  let { transfer, cancel, showFile }: Props = $props();
  const titleId = $props.id();

  const active = $derived(transfer.state === "running" || transfer.state === "waiting");
  const saved = $derived(transfer.saved[0]);
  const title = $derived(
    t(transfer.direction === "send" ? "transfer.send" : "transfer.receive", {
      content: transfer.is_text ? t("text") : countFiles(transfer.files_total),
      name: transfer.peer,
    }),
  );
  const status = $derived.by(() => {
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
  });
  const progress = $derived.by(() => {
    const seconds = secondsLeft(transfer);
    return [
      t("bytesOf", {
        done: formatBytes(transfer.bytes_done),
        total: formatBytes(transfer.bytes_total),
      }),
      t("speed", { speed: formatBytes(transfer.bytes_per_second) }),
      ...(seconds === null ? [] : [t("timeLeft", { time: formatSeconds(seconds) })]),
    ].join(" · ");
  });
</script>

<strong id={titleId}>{title}</strong>
<p class="state {transfer.state}" role="status">{status}</p>
{#if transfer.state === "running"}
  <progress max={Math.max(1, transfer.bytes_total)} value={transfer.bytes_done} aria-label={title}
  ></progress>
  <p class="hint">{progress}</p>
{/if}
<div class="actions">
  {#if active}
    <button aria-describedby={titleId} onclick={() => cancel(transfer.id)}>{t("cancel")}</button>
  {/if}
  {#if saved}
    <button aria-describedby={titleId} onclick={() => showFile(saved)}>{t("showFile")}</button>
  {/if}
</div>
