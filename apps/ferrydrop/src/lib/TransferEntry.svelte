<script lang="ts">
  import { formatBytes } from "./format";
  import { t } from "./i18n.svelte";
  import Icon from "./Icon.svelte";
  import { describe, describeProgress, describeState, isActive, share } from "./transfer";
  import type { Transfer } from "./types";

  interface Props {
    transfer: Transfer;
    cancel: (id: string) => Promise<unknown>;
    showFile: (path: string) => Promise<unknown>;
  }

  let { transfer, cancel, showFile }: Props = $props();
  const titleId = $props.id();

  const active = $derived(isActive(transfer));
  const saved = $derived(transfer.saved[0]);
</script>

<span class="avatar"><Icon name={transfer.direction === "send" ? "upload" : "download"} /></span>
<div class="entry">
  <strong id={titleId}>{describe(transfer)}</strong>
  <p class="state {transfer.state}">{describeState(transfer)}</p>
  {#if transfer.state === "running"}
    <progress value={share(transfer)} aria-labelledby={titleId}></progress>
    <p class="hint">
      {describeProgress(transfer)}
      <br />
      {t("bytesOf", {
        done: formatBytes(transfer.bytes_done),
        total: formatBytes(transfer.bytes_total),
      })}
    </p>
  {/if}
  <div class="actions">
    {#if active}
      <button aria-describedby={titleId} onclick={() => cancel(transfer.id)}>{t("cancel")}</button>
    {/if}
    {#if saved}
      <button aria-describedby={titleId} onclick={() => showFile(saved)}>
        <Icon name="folder" />{t("showFile")}
      </button>
    {/if}
  </div>
</div>
