<script lang="ts">
  import { isWebLink } from "./format";
  import { t } from "./i18n.svelte";

  interface Props {
    sender: string;
    text: string;
    openLink: (url: string) => Promise<unknown>;
  }

  let { sender, text, openLink }: Props = $props();

  let copied = $state(false);

  async function copy(): Promise<void> {
    await navigator.clipboard.writeText(text);
    copied = true;
  }
</script>

<strong>{t("messageFrom", { name: sender })}</strong>
<p class="message">{text}</p>
<div class="actions">
  <button onclick={copy}>{copied ? t("copied") : t("copy")}</button>
  {#if isWebLink(text)}
    <button onclick={() => openLink(text.trim())}>{t("openLink")}</button>
  {/if}
</div>
