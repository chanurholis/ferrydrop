<script lang="ts">
  import { onMount } from "svelte";

  import { formatBytes } from "./format";
  import { countFiles, t } from "./i18n.svelte";
  import Icon from "./Icon.svelte";
  import type { Offer, TrustedDevice } from "./types";

  interface Props {
    offer: Offer;
    answer: (id: string, accept: boolean) => Promise<void>;
    setTrusted: (device: TrustedDevice, trusted: boolean) => Promise<void>;
  }

  let { offer, answer, setTrusted }: Props = $props();

  const MAX_FILES = 8;

  let dialog: HTMLDialogElement;
  let trust = $state(false);

  onMount(() => dialog.showModal());

  async function accept(): Promise<void> {
    const { id, name } = offer.sender;
    if (trust && id) {
      await setTrusted({ id, name }, true);
    }
    await finish(true);
  }

  /** Closing the dialog first gives the focus back to where the user was. */
  async function finish(accept: boolean): Promise<void> {
    dialog.close();
    await answer(offer.id, accept);
  }

  /** Closing the dialog with the Escape key declines the offer. */
  function decline(event: Event): void {
    event.preventDefault();
    void finish(false);
  }
</script>

<dialog bind:this={dialog} oncancel={decline} aria-labelledby="offer-title">
  <h2 id="offer-title">
    {t("offer.title", { name: offer.sender.name, files: countFiles(offer.files.length) })}
  </h2>
  {#if offer.trust === "changed"}
    <p class="notice error" role="alert">{t("offer.changed", { name: offer.sender.name })}</p>
  {/if}
  <p class="hint">{formatBytes(offer.total_bytes)} · {offer.sender.address}</p>
  <ul class="files">
    {#each offer.files.slice(0, MAX_FILES) as file, index (index)}
      <li>
        <Icon name="file" />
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
    <button onclick={() => finish(false)}>{t("decline")}</button>
    <button class="primary" onclick={accept}><Icon name="check" />{t("accept")}</button>
  </div>
  {#if offer.sender.id}
    <label class="check">
      <input type="checkbox" bind:checked={trust} />
      {t("offer.trust")}
    </label>
  {/if}
</dialog>
