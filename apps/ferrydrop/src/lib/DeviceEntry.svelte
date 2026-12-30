<script lang="ts">
  import { t } from "./i18n.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import { describeProgress, describeState, isActive, share } from "./transfer";
  import type { Device, DeviceKind, Transfer } from "./types";

  interface Props {
    device: Device;
    isTrusted: boolean;
    /** Whether the device has the name of a trusted one, which can be an attack. */
    pretends: boolean;
    /** The newest transfer to this device. */
    transfer: Transfer | null;
    send: () => Promise<void>;
    cancel: (id: string) => Promise<unknown>;
    setTrusted: (trusted: boolean) => Promise<void>;
  }

  let { device, isTrusted, pretends, transfer, send, cancel, setTrusted }: Props = $props();
  const id = $props.id();

  const kinds = {
    phone: { icon: "phone", label: "device.phone" },
    computer: { icon: "computer", label: "device.computer" },
    browser: { icon: "globe", label: "device.browser" },
    server: { icon: "server", label: "device.server" },
  } as const satisfies Record<DeviceKind, { icon: IconName; label: string }>;

  let showsOptions = $state(false);
</script>

{#if pretends}
  <p class="state failed" role="alert">{t("offer.changed", { name: device.name })}</p>
{/if}
<div class="device">
  <button class="send" aria-label={t("sendTo", { name: device.name })} onclick={send}>
    <span class="avatar"><Icon name={kinds[device.kind].icon} /></span>
    <span class="who">
      <strong id="{id}-name">{device.name}</strong>
      <span class="hint">{device.model ?? t(kinds[device.kind].label)} · {device.address}</span>
    </span>
    <Icon name="send" />
  </button>
  <button
    class="round"
    aria-label={t("device.options", { name: device.name })}
    aria-expanded={showsOptions}
    onclick={() => (showsOptions = !showsOptions)}
  >
    <Icon name="more" />
  </button>
</div>
{#if showsOptions}
  <label class="check">
    <input
      type="checkbox"
      aria-label={`${t("trust")}: ${device.name}`}
      checked={isTrusted}
      onchange={(event) => setTrusted(event.currentTarget.checked)}
    />
    {t("trust")}
  </label>
{/if}
{#if transfer}
  <!-- The app reads this aloud once, in App.svelte. -->
  <div class="result">
    <p class="state {transfer.state}">
      {transfer.state === "running" ? describeProgress(transfer) : describeState(transfer)}
    </p>
    {#if isActive(transfer)}
      <button class="quiet" aria-describedby="{id}-name" onclick={() => cancel(transfer.id)}>
        {t("cancel")}
      </button>
      <progress value={share(transfer)} aria-labelledby="{id}-name"></progress>
    {/if}
  </div>
{/if}
