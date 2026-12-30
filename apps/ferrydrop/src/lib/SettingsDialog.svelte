<script lang="ts">
  import { onMount, untrack } from "svelte";

  import { pickFolder, saveSettings } from "./api";
  import { explain, t } from "./i18n.svelte";
  import Icon from "./Icon.svelte";
  import type { Overview, Settings, TrustedDevice } from "./types";

  interface Props {
    settings: Settings;
    isPhone: boolean;
    busy: boolean;
    trusted: TrustedDevice[];
    setTrusted: (device: TrustedDevice, trusted: boolean) => Promise<void>;
    saved: (overview: Overview) => void;
    close: () => void;
  }

  let { settings, isPhone, busy, trusted, setTrusted, saved, close }: Props = $props();

  let dialog: HTMLDialogElement;
  let changed = $state(untrack(() => ({ ...settings })));
  let error = $state<string | null>(null);
  let saving = $state(false);

  onMount(() => dialog.showModal());

  async function chooseFolder(): Promise<void> {
    changed.download_dir = (await pickFolder()) ?? changed.download_dir;
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    saving = true;
    error = null;
    try {
      saved(await saveSettings(changed));
      dialog.close();
    } catch (problem) {
      error = explain(problem);
    } finally {
      saving = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={close} aria-labelledby="settings-title">
  <h2 id="settings-title">{t("settings")}</h2>
  <form onsubmit={save}>
    <label class="field">
      <span>{t("settings.name")}</span>
      <input bind:value={changed.device_name} required maxlength="100" autocomplete="off" />
    </label>
    <div class="field">
      <span id="folder-label">{t("settings.folder")}</span>
      <output aria-labelledby="folder-label">{changed.download_dir}</output>
      {#if !isPhone}
        <button type="button" onclick={chooseFolder}>
          <Icon name="folder" />{t("settings.choose")}
        </button>
      {/if}
    </div>
    <label class="field">
      <span>{t("settings.port")}</span>
      <input type="number" bind:value={changed.port} required min="1024" max="65535" />
    </label>
    <label class="field">
      <span>{t("settings.language")}</span>
      <select bind:value={changed.language}>
        <option value="system">{t("settings.language.system")}</option>
        <option value="english" lang="en">English</option>
        <option value="indonesian" lang="id">Bahasa Indonesia</option>
      </select>
    </label>
    {#if !isPhone}
      <label class="check">
        <input type="checkbox" bind:checked={changed.keep_running} />
        {t("settings.keepRunning")}
      </label>
    {/if}

    {#if trusted.length > 0}
      <div class="field">
        <span id="trusted-label">{t("settings.trusted")}</span>
        <ul class="files" aria-labelledby="trusted-label">
          {#each trusted as device (device.id)}
            <li>
              <span title={device.id}>{device.name}</span>
              <button
                type="button"
                class="round"
                aria-label={t("settings.distrust", { name: device.name })}
                onclick={() => setTrusted(device, false)}
              >
                <Icon name="close" />
              </button>
            </li>
          {/each}
        </ul>
      </div>
    {/if}

    {#if error}
      <p class="state failed" role="alert">{error}</p>
    {/if}
    {#if busy}
      <p class="hint">{t("settings.busy")}</p>
    {/if}
    <div class="actions end">
      <button type="button" onclick={() => dialog.close()}>{t("close")}</button>
      <button class="primary" disabled={busy || saving}>{t("save")}</button>
    </div>
  </form>
</dialog>
