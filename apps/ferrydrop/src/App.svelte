<script lang="ts">
  import { onMount } from "svelte";

  import * as api from "./lib/api";
  import ActivityList from "./lib/ActivityList.svelte";
  import DeviceList from "./lib/DeviceList.svelte";
  import { Draft } from "./lib/draft.svelte";
  import DraftPanel from "./lib/DraftPanel.svelte";
  import { explain, language, t } from "./lib/i18n.svelte";
  import OfferDialog from "./lib/OfferDialog.svelte";
  import { Session } from "./lib/session.svelte";
  import SettingsDialog from "./lib/SettingsDialog.svelte";
  import SharingPanel from "./lib/SharingPanel.svelte";
  import type { CoreEvent, Device, TrustedDevice } from "./lib/types";

  const session = new Session();
  const draft = new Draft();

  let error = $state<string | null>(null);
  let dragging = $state(false);
  let settingsOpen = $state(false);
  let draftPanel: DraftPanel;

  // Screen readers need it to pronounce the texts.
  $effect(() => {
    document.documentElement.lang = language();
  });

  /** Runs an action and shows the problem if it does not work. */
  async function run<T>(action: () => Promise<T>): Promise<T | undefined> {
    error = null;
    try {
      return await action();
    } catch (problem) {
      error = explain(problem);
      return undefined;
    }
  }

  function handle(event: CoreEvent): void {
    session.handle(event);
    if (event.event === "transfer" && event.transfer.state === "done") {
      finishDraft(event.transfer.id);
    }
  }

  function finishDraft(transfer: string): void {
    const files = draft.arrived(transfer);
    if (files.length > 0) {
      void run(() => api.forgetFiles(files));
    }
  }

  async function start(): Promise<void> {
    const overview = await run(() => api.load(navigator.language));
    if (overview) {
      session.start(overview);
    }
  }

  async function addFolder(): Promise<void> {
    const path = await run(api.pickFolder);
    if (path) {
      draft.addFiles([path]);
    }
  }

  function openShareSheet(): Promise<unknown> {
    const isText = draft.kind === "text";
    return run(() => api.openShareSheet(isText ? [] : draft.files, isText ? draft.text : null));
  }

  async function addFiles(): Promise<void> {
    const paths = await run(api.pickFiles);
    if (paths?.length) {
      draft.addFiles(paths);
    }
  }

  /** Takes what another app opened with this one. */
  async function addOpened(): Promise<void> {
    const opened = await run(api.takeOpened);
    if (opened?.text) {
      draft.setText(opened.text);
    }
    if (opened?.files.length) {
      draft.addFiles(opened.files);
    }
    if (opened?.error) {
      error = opened.error;
    }
  }

  async function send(device: Device): Promise<void> {
    if (draft.isEmpty && draft.kind === "files") {
      await addFiles();
    }
    if (draft.isEmpty) {
      draftPanel.focus();
      return;
    }

    const pin = draft.pin.trim() || null;
    const id = await run(() =>
      draft.kind === "files"
        ? api.sendFiles(device.id, draft.files, pin)
        : api.sendText(device.id, draft.text, pin),
    );
    if (id) {
      draft.sentAs(id);
      // A small transfer can end before this app knows its id.
      if (session.hasArrived(id)) {
        finishDraft(id);
      }
    }
  }

  async function startSharing(pin: string): Promise<void> {
    const files = draft.kind === "files" ? draft.files : [];
    const links = await run(() => api.startSharing(files, pin.trim() || null));
    if (links) {
      session.sharingStarted(links);
    }
  }

  /** Changes whether files from a device are accepted without a question. */
  async function setTrusted(device: TrustedDevice, trusted: boolean): Promise<void> {
    const { id, name } = device;
    const all = await run(() => (trusted ? api.trustDevice({ id, name }) : api.distrustDevice(id)));
    session.trusted = all ?? session.trusted;
  }

  async function setVisible(visible: boolean): Promise<void> {
    const settings = session.overview?.settings;
    if (settings) {
      const overview = await run(() => api.saveSettings({ ...settings, visible }));
      if (overview) {
        session.start(overview);
      }
    }
  }

  async function answer(id: string, accept: boolean): Promise<void> {
    session.removeOffer(id);
    const valid = await run(() => api.answer(id, accept));
    if (valid === false && accept) {
      error = t("offer.gone");
    }
  }

  onMount(() => {
    const stops: (() => void)[] = [];
    let closed = false;
    const keep = (stop: () => void) => (closed ? stop() : stops.push(stop));

    void (async () => {
      // Listen first, so that nothing is missed.
      keep(await api.onCoreEvent(handle));
      keep(await api.onOpened(addOpened));
      keep(
        await api.onDrag({
          over: () => (dragging = true),
          leave: () => (dragging = false),
          drop: (paths) => {
            dragging = false;
            draft.addFiles(paths);
          },
        }),
      );
      await start();
      // After a problem, this message must stay.
      if (session.overview) {
        await addOpened();
      }
    })();

    return () => {
      closed = true;
      stops.forEach((stop) => stop());
    };
  });
</script>

<header>
  <h1>FerryDrop</h1>
  {#if session.overview}
    <label>
      <input
        type="checkbox"
        role="switch"
        checked={session.overview.settings.visible}
        disabled={session.busy}
        onchange={(event) => setVisible(event.currentTarget.checked)}
      />
      {t("visibleAs", { name: session.overview.settings.device_name })}
    </label>
    <button onclick={() => (settingsOpen = true)}>{t("settings")}</button>
  {/if}
</header>

{#if error}
  <div class="notice error" role="alert">
    <p>{error}</p>
    {#if session.overview}
      <button onclick={() => (error = null)}>{t("close")}</button>
    {:else}
      <button onclick={start}>{t("tryAgain")}</button>
    {/if}
  </div>
{/if}

{#if session.overview?.port && session.overview.port !== session.overview.settings.port}
  <div class="notice" role="status">
    <p>
      {t("portInUse", {
        wanted: session.overview.settings.port,
        port: session.overview.port,
      })}
    </p>
  </div>
{/if}

{#if session.overview?.is_phone}
  <p class="hint below-header">{t("phone.keepOpen")}</p>
{/if}

<main>
  <div class="column">
    <DraftPanel
      bind:this={draftPanel}
      {draft}
      {addFiles}
      addFolder={session.overview?.is_phone ? null : addFolder}
      openShareSheet={session.overview?.has_share_sheet ? openShareSheet : null}
    />
    <DeviceList
      visible={session.overview?.settings.visible ?? true}
      devices={session.devices}
      trusted={session.trusted}
      {setTrusted}
      {send}
      search={() => run(api.search)}
      add={(address) => run(() => api.addDevice(address))}
    />
    <SharingPanel
      links={session.links}
      end={session.sharingEnd}
      start={startSharing}
      stop={() => run(api.stopSharing)}
    />
  </div>
  <ActivityList
    activity={session.activity}
    cancel={(id) => run(() => api.cancel(id))}
    showFile={(path) => run(() => api.showFile(path))}
    openLink={(url) => run(() => api.openLink(url))}
  />
</main>

{#if session.offers[0]}
  {#key session.offers[0].id}
    <OfferDialog offer={session.offers[0]} {answer} {setTrusted} />
  {/key}
{/if}

{#if settingsOpen && session.overview}
  <SettingsDialog
    settings={session.overview.settings}
    isPhone={session.overview.is_phone}
    busy={session.busy}
    trusted={session.trusted}
    {setTrusted}
    saved={(overview) => session.start(overview)}
    close={() => (settingsOpen = false)}
  />
{/if}

{#if dragging}
  <div class="drop-hint" aria-hidden="true">{t("dropHere")}</div>
{/if}
