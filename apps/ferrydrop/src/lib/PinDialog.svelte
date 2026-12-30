<script lang="ts">
  import { onMount } from "svelte";

  import { t } from "./i18n.svelte";
  import Icon from "./Icon.svelte";
  import type { Device } from "./types";

  interface Props {
    /** The device that asks. */
    device: Device;
    /** Whether the last PIN was wrong. */
    wrong: boolean;
    send: (device: Device, pin: string) => Promise<void>;
    close: () => void;
  }

  let { device, wrong, send, close }: Props = $props();

  let dialog: HTMLDialogElement;
  let pin = $state("");

  onMount(() => dialog.showModal());

  function submit(event: SubmitEvent): void {
    event.preventDefault();
    dialog.close();
    void send(device, pin.trim());
  }
</script>

<dialog bind:this={dialog} onclose={close} aria-labelledby="pin-title">
  <form onsubmit={submit}>
    <h2 id="pin-title">{t("pin.title", { name: device.name })}</h2>
    {#if wrong}
      <p class="state failed" role="alert">{t("pin.wrong")}</p>
    {/if}
    <label class="field">
      <span>{t("pin")}</span>
      <input bind:value={pin} required autocomplete="off" inputmode="numeric" />
      <small>{t("pin.hint")}</small>
    </label>
    <div class="actions end">
      <button type="button" onclick={() => dialog.close()}>{t("cancel")}</button>
      <button class="primary"><Icon name="send" />{t("send")}</button>
    </div>
  </form>
</dialog>
