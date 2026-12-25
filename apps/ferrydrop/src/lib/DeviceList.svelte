<script lang="ts">
  import { t } from "./i18n";
  import type { Device, DeviceKind } from "./types";

  interface Props {
    devices: Device[];
    send: (device: Device) => Promise<void>;
    search: () => Promise<unknown>;
    add: (address: string) => Promise<unknown>;
  }

  let { devices, send, search, add }: Props = $props();

  let address = $state("");
  let searching = $state(false);
  let adding = $state(false);

  const kinds = {
    phone: "device.phone",
    computer: "device.computer",
    browser: "device.browser",
    server: "device.server",
  } as const satisfies Record<DeviceKind, string>;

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

<section aria-labelledby="devices-title">
  <div class="title">
    <h2 id="devices-title">{t("devices")}</h2>
    <button class="quiet" onclick={searchAgain} disabled={searching}>{t("search")}</button>
  </div>

  <div aria-live="polite">
    {#if devices.length > 0}
      <p class="hint">{t("devices.hint")}</p>
      <ul class="devices">
        {#each devices as device (device.id)}
          <li>
            <button aria-label={t("sendTo", { name: device.name })} onclick={() => send(device)}>
              <strong>{device.name}</strong>
              <span>{device.model ?? t(kinds[device.kind])} · {device.address}</span>
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="hint">{t("devices.empty")}</p>
    {/if}
  </div>

  <details>
    <summary>{t("addDevice")}</summary>
    <form onsubmit={addAddress}>
      <input
        bind:value={address}
        required
        autocomplete="off"
        placeholder="192.168.1.20"
        aria-label={t("addDevice.label")}
      />
      <button disabled={adding}>{t("add")}</button>
    </form>
  </details>
</section>
