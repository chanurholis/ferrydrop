<script lang="ts">
  import { looksLike } from "./format";
  import { t } from "./i18n.svelte";
  import type { Device, DeviceKind, TrustedDevice } from "./types";

  interface Props {
    visible: boolean;
    devices: Device[];
    trusted: TrustedDevice[];
    setTrusted: (device: TrustedDevice, trusted: boolean) => Promise<void>;
    send: (device: Device) => Promise<void>;
    search: () => Promise<unknown>;
    add: (address: string) => Promise<unknown>;
  }

  let { visible, devices, trusted, setTrusted, send, search, add }: Props = $props();

  let address = $state("");
  let searching = $state(false);
  let adding = $state(false);

  const kinds = {
    phone: "device.phone",
    computer: "device.computer",
    browser: "device.browser",
    server: "device.server",
  } as const satisfies Record<DeviceKind, string>;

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

<section aria-labelledby="devices-title">
  <div class="title">
    <h2 id="devices-title">{t("devices")}</h2>
    <button class="quiet" onclick={searchAgain} disabled={searching || !visible}>
      {t("search")}
    </button>
  </div>

  <div aria-live="polite">
    {#if devices.length > 0}
      <p class="hint">{t("devices.hint")}</p>
      <ul class="devices">
        {#each devices as device (device.id)}
          <li>
            {#if pretends(device)}
              <p class="state failed" role="alert">{t("offer.changed", { name: device.name })}</p>
            {/if}
            <button aria-label={t("sendTo", { name: device.name })} onclick={() => send(device)}>
              <strong>{device.name}</strong>
              <span>{device.model ?? t(kinds[device.kind])} · {device.address}</span>
            </button>
            <label>
              <input
                type="checkbox"
                aria-label={`${t("trust")}: ${device.name}`}
                checked={isTrusted(device)}
                onchange={(event) => setTrusted(device, event.currentTarget.checked)}
              />
              {t("trust")}
            </label>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="hint">{visible ? t("devices.empty") : t("devices.hidden")}</p>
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
