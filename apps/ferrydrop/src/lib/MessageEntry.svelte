<script lang="ts">
  import { isWebLink } from "./format";
  import { t } from "./i18n.svelte";
  import type { Sender, Trust } from "./types";

  interface Props {
    sender: Sender;
    trust: Trust;
    text: string;
    openLink: (url: string) => Promise<unknown>;
  }

  let { sender, trust, text, openLink }: Props = $props();

  let copied = $state(false);

  async function copy(): Promise<void> {
    await navigator.clipboard.writeText(text);
    copied = true;
  }
</script>

<strong>{t("messageFrom", { name: sender.name })}</strong>
{#if trust === "changed"}
  <p class="state failed" role="alert">{t("offer.changed", { name: sender.name })}</p>
{/if}
<p class="hint">{sender.address}</p>
<p class="message">{text}</p>
<div class="actions">
  <button onclick={copy}>{copied ? t("copied") : t("copy")}</button>
  {#if isWebLink(text)}
    <button onclick={() => openLink(text.trim())}>{t("openLink")}</button>
  {/if}
</div>
