<script lang="ts">
  import DeviceEntry from "./DeviceEntry.svelte";
  import { looksLike } from "./format";
  import { t } from "./i18n.svelte";
  import Icon from "./Icon.svelte";
  import type { Device, Transfer, TrustedDevice } from "./types";

  interface Props {
    visible: boolean;
    devices: Device[];
    trusted: TrustedDevice[];
    setTrusted: (device: TrustedDevice, trusted: boolean) => Promise<void>;
    send: (device: Device) => Promise<void>;
    cancel: (id: string) => Promise<unknown>;
    /** Returns the newest transfer to a device. */
    latestTo: (device: string) => Transfer | null;
    search: () => Promise<unknown>;
    add: (address: string) => Promise<unknown>;
    /** Shows how to share with a device that has no app. */
    showBrowser: () => void;
  }

  let {
    visible,
    devices,
    trusted,
    setTrusted,
    send,
    cancel,
    latestTo,
    search,
    add,
    showBrowser,
  }: Props = $props();

  let address = $state("");
  let searching = $state(false);
  let adding = $state(false);

  const isTrusted = (device: Device) => trusted.some(({ id }) => id === device.id);
  /** Another device with the name of a trusted one can be an attack. */
  const pretends = (device: Device) =>
    !isTrusted(device) && trusted.some(({ name }) => looksLike(name, device.name));

  async function searchAgain(): Promise<void> {
    searching = true;
    await search();
    searching = false;
  }

  async function addAddress(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    adding = true;
    if (await add(address)) {
      address = "";
    }
    adding = false;
  }
</script>

<section class="panel" aria-labelledby="devices-title">
  <div class="title">
    <h2 id="devices-title">{t("devices")}</h2>
    <button class="quiet" onclick={searchAgain} disabled={searching || !visible}>
      <Icon name="search" />{t("search")}
    </button>
  </div>

  {#if devices.length > 0}
    <p class="hint">{t("devices.hint")}</p>
  {:else}
    <div class="empty" role="status">
      <span class={["avatar", { searching: visible }]}>
        <Icon name={visible ? "phone" : "close"} />
      </span>
      <p class="hint">{visible ? t("devices.empty") : t("devices.hidden")}</p>
    </div>
  {/if}
  <ul class="devices" aria-labelledby="devices-title">
    {#each devices as device (device.id)}
      <li>
        <DeviceEntry
          {device}
          {cancel}
          isTrusted={isTrusted(device)}
          pretends={pretends(device)}
          transfer={latestTo(device.id)}
          send={() => send(device)}
          setTrusted={(value) => setTrusted(device, value)}
        />
      </li>
    {/each}
  </ul>

  <button class="quiet" onclick={showBrowser}><Icon name="browser" />{t("devices.noApp")}</button>
  <details>
    <summary>{t("addDevice")}</summary>
    <form class="inline" onsubmit={addAddress}>
      <input
        bind:value={address}
        required
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        placeholder="192.168.1.20"
        aria-label={t("addDevice.label")}
      />
      <button disabled={adding}>{t("add")}</button>
    </form>
  </details>
</section>
