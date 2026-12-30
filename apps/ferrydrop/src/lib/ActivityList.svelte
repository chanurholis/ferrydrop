<script lang="ts">
  import { t } from "./i18n.svelte";
  import Icon from "./Icon.svelte";
  import MessageEntry from "./MessageEntry.svelte";
  import type { Activity } from "./session.svelte";
  import { isActive } from "./transfer";
  import TransferEntry from "./TransferEntry.svelte";

  interface Props {
    activity: Activity[];
    clear: () => void;
    cancel: (id: string) => Promise<unknown>;
    showFile: (path: string) => Promise<unknown>;
    openLink: (url: string) => Promise<unknown>;
  }

  let { activity, clear, cancel, showFile, openLink }: Props = $props();

  const hasEnded = $derived(
    activity.some((entry) => entry.kind === "message" || !isActive(entry.transfer)),
  );
</script>

<section class="panel" aria-labelledby="activity-title">
  <div class="title">
    <h2 id="activity-title">{t("activity")}</h2>
    {#if hasEnded}
      <button class="quiet" onclick={clear}>{t("activity.clear")}</button>
    {/if}
  </div>

  {#if activity.length === 0}
    <div class="empty">
      <span class="avatar"><Icon name="activity" /></span>
      <p class="hint">{t("activity.empty")}</p>
    </div>
  {/if}

  <ul class="activity" aria-labelledby="activity-title">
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
