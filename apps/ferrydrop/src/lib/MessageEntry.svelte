<script lang="ts">
  import CopyButton from "./CopyButton.svelte";
  import { isWebLink } from "./format";
  import { t } from "./i18n.svelte";
  import Icon from "./Icon.svelte";
  import type { Sender, Trust } from "./types";

  interface Props {
    sender: Sender;
    trust: Trust;
    text: string;
    openLink: (url: string) => Promise<unknown>;
  }

  let { sender, trust, text, openLink }: Props = $props();
</script>

<span class="avatar"><Icon name="message" /></span>
<div class="entry">
  <strong>{t("messageFrom", { name: sender.name })}</strong>
  {#if trust === "changed"}
    <p class="state failed" role="alert">{t("offer.changed", { name: sender.name })}</p>
  {/if}
  <p class="hint">{sender.address}</p>
  <p class="message">{text}</p>
  <div class="actions">
    <CopyButton {text} label={t("copy")} />
    {#if isWebLink(text)}
      <button onclick={() => openLink(text.trim())}><Icon name="globe" />{t("openLink")}</button>
    {/if}
  </div>
</div>
