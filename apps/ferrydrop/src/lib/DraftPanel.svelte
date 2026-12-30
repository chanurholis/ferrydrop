<script lang="ts">
  import type { Draft } from "./draft.svelte";
  import { fileName } from "./format";
  import { countFiles, t } from "./i18n.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    draft: Draft;
    addFiles: () => Promise<void>;
    /** Phones cannot send folders. */
    addFolder: (() => Promise<void>) | null;
    /** Opens the share sheet of the system, if it has one. */
    openShareSheet: (() => Promise<unknown>) | null;
  }

  let { draft, addFiles, addFolder, openShareSheet }: Props = $props();

  const isPhone = $derived(addFolder === null);
  const kinds = [
    { kind: "files", icon: "file", label: "files" },
    { kind: "text", icon: "text", label: "text" },
  ] as const;

  let addButton = $state<HTMLButtonElement>();
  let textInput = $state<HTMLTextAreaElement>();

  /** Moves the focus to where the user can choose what to send. */
  export function focus(): void {
    (draft.kind === "files" ? addButton : textInput)?.focus();
  }
</script>

<section class="panel" aria-labelledby="draft-title">
  <h2 id="draft-title">{t("whatToSend")}</h2>

  <div class="segments" role="radiogroup" aria-labelledby="draft-title">
    {#each kinds as { kind, icon, label } (kind)}
      <label>
        <input type="radio" name="kind" value={kind} bind:group={draft.kind} />
        <Icon name={icon} />
        {t(label)}
      </label>
    {/each}
  </div>

  {#if draft.kind === "files"}
    <div class={["drop", { filled: draft.files.length > 0 }]}>
      {#if draft.files.length > 0}
        <ul class="files">
          {#each draft.files as path (path)}
            <li>
              <Icon name="file" />
              <!-- On a phone, the folder is only a copy that belongs to this app. -->
              <span title={isPhone ? undefined : path}>{fileName(path)}</span>
              <button
                class="round"
                aria-label={t("removeFile", { name: fileName(path) })}
                onclick={() => draft.removeFile(path)}
              >
                <Icon name="close" />
              </button>
            </li>
          {/each}
        </ul>
        <div class="title">
          <p class="hint">{countFiles(draft.files.length)}</p>
          <button class="quiet" onclick={() => draft.removeAllFiles()}>{t("removeAll")}</button>
        </div>
      {:else}
        <p class="hint">{t(isPhone ? "phone.filesEmpty" : "files.empty")}</p>
      {/if}
      <div class="actions">
        <button bind:this={addButton} onclick={addFiles}>
          <Icon name="file" />{t("addFiles")}
        </button>
        {#if addFolder}
          <button onclick={addFolder}><Icon name="folder" />{t("addFolder")}</button>
        {/if}
      </div>
    </div>
  {:else}
    <textarea
      bind:this={textInput}
      bind:value={draft.text}
      oninput={() => draft.changed()}
      aria-label={t("text.label")}
      rows="5"></textarea>
  {/if}

  {#if openShareSheet}
    <button onclick={openShareSheet} disabled={draft.isEmpty}>
      <Icon name="upload" />{t("openShareSheet")}
    </button>
  {/if}
</section>
