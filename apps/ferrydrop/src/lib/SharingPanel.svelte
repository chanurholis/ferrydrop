<script lang="ts">
  import { t } from "./i18n.svelte";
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

<section aria-labelledby="sharing-title">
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
    <p class="hint">{t("sharing.warning")}</p>
    <button onclick={stop}>{t("sharing.stop")}</button>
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
      <button disabled={starting}>{t("sharing.start")}</button>
    </form>
  {/if}
</section>
