<script lang="ts">
  import CopyButton from "./CopyButton.svelte";
  import { t } from "./i18n.svelte";
  import Icon from "./Icon.svelte";
  import type { Link, SharingEnd } from "./types";

  interface Props {
    links: Link[];
    end: SharingEnd | null;
    start: (pin: string) => Promise<void>;
    stop: () => Promise<unknown>;
  }

  let { links, end, start, stop }: Props = $props();

  let pin = $state("");
  let starting = $state(false);
  let startButton = $state<HTMLButtonElement>();

  /** Moves the focus to the button that opens the page. */
  export function focus(): void {
    startButton?.focus();
  }

  async function show(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    starting = true;
    await start(pin);
    starting = false;
  }

  function image(link: Link): string {
    return `data:image/svg+xml,${encodeURIComponent(link.qr_code)}`;
  }
</script>

<section class="panel" aria-labelledby="sharing-title">
  <h2 id="sharing-title">{t("sharing")}</h2>

  {#if links[0]}
    <p>{t("sharing.scan")}</p>
    <img
      class="qr-code"
      src={image(links[0])}
      alt={t("sharing.qrCode", { url: links[0].url })}
      width="240"
      height="240"
    />
    <p class="link">{links[0].url}</p>
    <div class="actions">
      <CopyButton text={links[0].url} label={t("sharing.copyLink")} />
      <button onclick={stop}><Icon name="close" />{t("sharing.stop")}</button>
    </div>
    {#if links.length > 1}
      <details>
        <summary>{t("sharing.otherLinks")}</summary>
        <ul>
          {#each links.slice(1) as link (link.url)}
            <li class="link">{link.url}</li>
          {/each}
        </ul>
      </details>
    {/if}
    <p class="hint warning"><Icon name="warning" />{t("sharing.warning")}</p>
  {:else}
    <p class="hint">{t("sharing.hint")}</p>
    {#if end === "unused" || end === "wrong_pin"}
      <p role="status">{t(`sharing.ended.${end}`)}</p>
    {/if}
    <form onsubmit={show}>
      <label class="field pin">
        <span>{t("sharing.pin")}</span>
        <input bind:value={pin} autocomplete="off" inputmode="numeric" />
      </label>
      <button bind:this={startButton} class="primary" disabled={starting}>
        <Icon name="browser" />{t("sharing.start")}
      </button>
    </form>
  {/if}
</section>
