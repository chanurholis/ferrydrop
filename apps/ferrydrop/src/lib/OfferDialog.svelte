<script lang="ts">
  import { onMount } from "svelte";

  import { formatBytes } from "./format";
  import { countFiles, t } from "./i18n";
  import type { Offer } from "./types";

  interface Props {
    offer: Offer;
    answer: (id: string, accept: boolean) => Promise<void>;
  }

  let { offer, answer }: Props = $props();

  const MAX_FILES = 8;

  let dialog: HTMLDialogElement;

  onMount(() => dialog.showModal());

  /** Closing the dialog with the Escape key declines the offer. */
  function decline(event: Event): void {
    event.preventDefault();
    void answer(offer.id, false);
  }
</script>

<dialog bind:this={dialog} oncancel={decline} aria-labelledby="offer-title">
  <h2 id="offer-title">
    {t("offer.title", { name: offer.sender.name, files: countFiles(offer.files.length) })}
  </h2>
  <p class="hint">{formatBytes(offer.total_bytes)} · {offer.sender.address}</p>
  <ul class="files">
    {#each offer.files.slice(0, MAX_FILES) as file, index (index)}
      <li>
        <span title={file.name}>{file.name}</span>
        <small>{formatBytes(file.size)}</small>
      </li>
    {/each}
  </ul>
  {#if offer.files.length > MAX_FILES}
    <p class="hint">{t("moreFiles", { count: offer.files.length - MAX_FILES })}</p>
  {/if}
  <div class="actions end">
    <!-- The first button gets the focus, so pressing Enter by accident saves nothing. -->
    <button onclick={() => answer(offer.id, false)}>{t("decline")}</button>
    <button class="primary" onclick={() => answer(offer.id, true)}>{t("accept")}</button>
  </div>
</dialog>
