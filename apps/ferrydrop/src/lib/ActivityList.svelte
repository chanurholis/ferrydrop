<script lang="ts">
  import { t } from "./i18n.svelte";
  import MessageEntry from "./MessageEntry.svelte";
  import type { Activity } from "./session.svelte";
  import TransferEntry from "./TransferEntry.svelte";

  interface Props {
    activity: Activity[];
    cancel: (id: string) => Promise<unknown>;
    showFile: (path: string) => Promise<unknown>;
    openLink: (url: string) => Promise<unknown>;
  }

  let { activity, cancel, showFile, openLink }: Props = $props();
</script>

<section aria-labelledby="activity-title">
  <h2 id="activity-title">{t("activity")}</h2>

  {#if activity.length === 0}
    <p class="hint">{t("activity.empty")}</p>
  {/if}

  <ul class="activity">
    {#each activity as entry (entry.id)}
      <li>
        {#if entry.kind === "message"}
          <MessageEntry sender={entry.sender} trust={entry.trust} text={entry.text} {openLink} />
        {:else}
          <TransferEntry transfer={entry.transfer} {cancel} {showFile} />
        {/if}
      </li>
    {/each}
  </ul>
</section>
