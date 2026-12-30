<script lang="ts">
  import { t } from "./i18n.svelte";
  import Icon from "./Icon.svelte";

  let { text, label }: { text: string; label: string } = $props();

  let copied = $state(false);

  async function copy(): Promise<void> {
    await navigator.clipboard.writeText(text);
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }
</script>

<button onclick={copy}>
  <Icon name={copied ? "check" : "file"} />{copied ? t("copied") : label}
</button>
