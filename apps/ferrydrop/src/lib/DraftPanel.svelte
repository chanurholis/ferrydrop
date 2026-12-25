<script lang="ts">
  import type { Draft } from "./draft.svelte";
  import { fileName } from "./format";
  import { t } from "./i18n.svelte";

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

  let addButton = $state<HTMLButtonElement>();
  let textInput = $state<HTMLTextAreaElement>();

  /** Moves the focus to where the user can choose what to send. */
  export function focus(): void {
    (draft.kind === "files" ? addButton : textInput)?.focus();
  }
</script>

<section aria-labelledby="draft-title">
  <h2 id="draft-title">{t("whatToSend")}</h2>

  <div class="choices" role="radiogroup" aria-labelledby="draft-title">
    <label>
      <input type="radio" name="kind" value="files" bind:group={draft.kind} />
      {t("files")}
    </label>
    <label>
      <input type="radio" name="kind" value="text" bind:group={draft.kind} />
      {t("text")}
    </label>
  </div>

  {#if draft.kind === "files"}
    {#if draft.files.length > 0}
      <ul class="files">
        {#each draft.files as path (path)}
          <li>
            <!-- On a phone, the folder is only a copy that belongs to this app. -->
            <span title={isPhone ? undefined : path}>{fileName(path)}</span>
            <button
              class="quiet"
              aria-label={t("removeFile", { name: fileName(path) })}
              onclick={() => draft.removeFile(path)}
            >
              ×
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="hint">{t(isPhone ? "phone.filesEmpty" : "files.empty")}</p>
    {/if}
    <div class="actions">
      <button bind:this={addButton} onclick={addFiles}>{t("addFiles")}</button>
      {#if addFolder}
        <button onclick={addFolder}>{t("addFolder")}</button>
      {/if}
    </div>
  {:else}
    <textarea
      bind:this={textInput}
      bind:value={draft.text}
      oninput={() => draft.changed()}
      aria-label={t("text.label")}
      rows="4"></textarea>
  {/if}

  <label class="field pin">
    <span>{t("pin")}</span>
    <input
      bind:value={draft.pin}
      autocomplete="off"
      inputmode="numeric"
      aria-describedby="pin-hint"
    />
    <small id="pin-hint">{t("pin.hint")}</small>
  </label>

  {#if openShareSheet}
    <button onclick={openShareSheet} disabled={draft.isEmpty}>{t("openShareSheet")}</button>
  {/if}
</section>
