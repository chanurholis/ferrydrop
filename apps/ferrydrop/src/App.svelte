<script lang="ts">
  import { onMount, tick, untrack } from "svelte";

  import * as api from "./lib/api";
  import ActivityList from "./lib/ActivityList.svelte";
  import DeviceList from "./lib/DeviceList.svelte";
  import { Draft } from "./lib/draft.svelte";
  import DraftPanel from "./lib/DraftPanel.svelte";
  import { explain, language, t } from "./lib/i18n.svelte";
  import Icon, { type IconName } from "./lib/Icon.svelte";
  import logo from "../src-tauri/icons/icon.svg";
  import OfferDialog from "./lib/OfferDialog.svelte";
  import PinDialog from "./lib/PinDialog.svelte";
  import { Session } from "./lib/session.svelte";
  import SettingsDialog from "./lib/SettingsDialog.svelte";
  import SharingPanel from "./lib/SharingPanel.svelte";
  import { describe, describeState, needsPin } from "./lib/transfer";
  import type { CoreEvent, Device, TrustedDevice } from "./lib/types";

  const session = new Session();
  const draft = new Draft();

  let error = $state<string | null>(null);
  let dragging = $state(false);
  let settingsOpen = $state(false);
  const settings = $derived(session.overview?.settings);
  let draftPanel: DraftPanel;
  let sharingPanel: SharingPanel;

  /** A narrow window only shows one of these at a time. A wide one shows all of them. */
  type View = "send" | "browser" | "activity";
  const views = [
    { id: "send", icon: "send", label: "send" },
    { id: "browser", icon: "browser", label: "views.browser" },
    { id: "activity", icon: "activity", label: "activity" },
  ] as const satisfies { id: View; icon: IconName; label: string }[];
  let view = $state<View>("send");

  /** The last transfer of this window. */
  let sent: { id: string; device: Device } | null = null;
  /** The PINs that the user entered, so that nobody has to enter one twice. */
  const pins: Record<string, string> = {};
  let pinRequest = $state<{ device: Device; wrong: boolean } | null>(null);

  // Screen readers need it to pronounce the texts.
  $effect(() => {
    document.documentElement.lang = language();
  });

  // A new file or text has nothing to do with the last result.
  $effect(() => {
    void draft.revision;
    untrack(() => session.forgetResults());
  });

  $effect(() => {
    if (view === "activity" && session.unseen > 0) {
      session.unseen = 0;
    }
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
    if (event.event === "transfer") {
      settle(event.transfer.id);
    }
  }

  /** Handles the end of a transfer that this window started. */
  function settle(id: string): void {
    const transfer = session.transfer(id);
    if (transfer?.state === "done") {
      finishDraft(id);
    } else if (transfer && needsPin(transfer) && sent?.id === id) {
      delete pins[sent.device.id];
      pinRequest = { device: sent.device, wrong: transfer.error?.kind === "wrong_pin" };
      sent = null;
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
    if (opened?.text || opened?.files.length) {
      view = "send";
    }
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

    const pin = pins[device.id] ?? null;
    const id = await run(() =>
      draft.kind === "files"
        ? api.sendFiles(device.id, draft.files, pin)
        : api.sendText(device.id, draft.text, pin),
    );
    if (id) {
      sent = { id, device };
      draft.sentAs(id);
      session.sentTo(device.id, id);
      // A small transfer can end before this app knows its id.
      settle(id);
    }
  }

  async function sendWithPin(device: Device, pin: string): Promise<void> {
    pins[device.id] = pin;
    await send(device);
  }

  async function showBrowser(): Promise<void> {
    view = "browser";
    await tick();
    sharingPanel.focus();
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
    if (settings) {
      const overview = await run(() => api.saveSettings({ ...settings, visible }));
      if (overview) {
        session.start(overview);
      }
    }
  }

  async function answer(id: string, accept: boolean): Promise<void> {
    session.removeOffer(id);
    if (accept) {
      view = "activity";
    }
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
            view = "send";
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
  <img src={logo} alt="" width="36" height="36" />
  <h1>FerryDrop</h1>
  {#if settings}
    <label class="visibility">
      <span>
        {settings.visible ? t("visibleAs", { name: settings.device_name }) : t("hidden")}
      </span>
      <input
        type="checkbox"
        role="switch"
        aria-label={t("visibleAs", { name: settings.device_name })}
        checked={settings.visible}
        disabled={session.busy}
        onchange={(event) => setVisible(event.currentTarget.checked)}
      />
    </label>
    <button class="round" aria-label={t("settings")} onclick={() => (settingsOpen = true)}>
      <Icon name="settings" />
    </button>
  {/if}
</header>

<main>
  {#if error}
    <div class="notice error" role="alert">
      <Icon name="warning" />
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
      <Icon name="warning" />
      <p>
        {t("portInUse", {
          wanted: session.overview.settings.port,
          port: session.overview.port,
        })}
      </p>
    </div>
  {/if}
  {#if session.overview?.is_phone}
    <p class="hint">{t("phone.keepOpen")}</p>
  {/if}

  <div class="views" data-view={view}>
    <div class="view" data-id="send">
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
        latestTo={(device) => session.latestTo(device)}
        {setTrusted}
        {send}
        {showBrowser}
        cancel={(id) => run(() => api.cancel(id))}
        search={() => run(api.search)}
        add={(address) => run(() => api.addDevice(address))}
      />
    </div>
    <div class="view" data-id="browser">
      <SharingPanel
        bind:this={sharingPanel}
        links={session.links}
        end={session.sharingEnd}
        start={startSharing}
        stop={() => run(api.stopSharing)}
      />
    </div>
    <div class="view" data-id="activity">
      <ActivityList
        activity={session.activity}
        clear={() => session.clearActivity()}
        cancel={(id) => run(() => api.cancel(id))}
        showFile={(path) => run(() => api.showFile(path))}
        openLink={(url) => run(() => api.openLink(url))}
      />
    </div>
  </div>
</main>

<nav aria-label={t("views")}>
  {#each views as { id, icon, label } (id)}
    <button aria-current={view === id ? "page" : undefined} onclick={() => (view = id)}>
      <Icon name={icon} />
      {t(label)}
      {#if id === "activity" && session.unseen > 0}
        <span class="badge" aria-label={t("activity.new", { count: session.unseen })}>
          {session.unseen}
        </span>
      {/if}
    </button>
  {/each}
</nav>

<!-- The lists can be hidden or show the same transfer twice, so this is the only place that is read aloud. -->
<p class="unseen" role="status">
  {#if session.changed}
    {describe(session.changed)}: {describeState(session.changed)}
  {/if}
</p>

{#if session.offers[0]}
  {#key session.offers[0].id}
    <OfferDialog offer={session.offers[0]} {answer} {setTrusted} />
  {/key}
{/if}

{#if pinRequest}
  <PinDialog {...pinRequest} send={sendWithPin} close={() => (pinRequest = null)} />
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
