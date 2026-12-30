import { invoke } from "@tauri-apps/api/core";
import { listen, TauriEvent } from "@tauri-apps/api/event";

import type { CoreEvent, Device, Link, Opened, Overview, Settings, TrustedDevice } from "./types";

/** Goes online. `language` is the language of the system, such as "id-ID". */
export const load = (language: string) => invoke<Overview>("load", { language });
export const search = () => invoke<void>("search");
export const addDevice = (address: string) => invoke<Device>("add_device", { address });
export const pickFiles = () => invoke<string[]>("pick_files");
export const pickFolder = () => invoke<string | null>("pick_folder");
export const sendFiles = (deviceId: string, paths: string[], pin: string | null) =>
  invoke<string>("send_files", { deviceId, paths, pin });
export const sendText = (deviceId: string, text: string, pin: string | null) =>
  invoke<string>("send_text", { deviceId, text, pin });
export const answer = (offerId: string, accept: boolean) =>
  invoke<boolean>("answer", { offerId, accept });
export const cancel = (transferId: string) => invoke<boolean>("cancel", { transferId });
export const trustDevice = (device: TrustedDevice) =>
  invoke<TrustedDevice[]>("trust_device", { device });
export const distrustDevice = (id: string) => invoke<TrustedDevice[]>("distrust_device", { id });
export const startSharing = (paths: string[], pin: string | null) =>
  invoke<Link[]>("start_sharing", { paths, pin });
export const stopSharing = () => invoke<void>("stop_sharing");
export const openShareSheet = (paths: string[], text: string | null) =>
  invoke<void>("open_share_sheet", { paths, text });
export const saveSettings = (settings: Settings) => invoke<Overview>("save_settings", { settings });
export const showFile = (path: string) => invoke<void>("show_file", { path });
export const takeOpened = () => invoke<Opened>("take_opened");
/** Deletes copies of files that were sent. Files of the user are never deleted. */
export const forgetFiles = (paths: string[]) => invoke<void>("forget_files", { paths });
export const openLink = (url: string) => invoke<void>("open_link", { url });

export const onCoreEvent = (handle: (event: CoreEvent) => void) =>
  listen<CoreEvent>("core", ({ payload }) => handle(payload));

/** Tells when another app opened files or a text with this one. */
export const onOpened = (handle: () => void) => listen("opened", handle);

export interface DragHandlers {
  over: () => void;
  leave: () => void;
  drop: (paths: string[]) => void;
}

/** Tells when files are dragged over the window. Returns a function that stops it. */
export async function onDrag(handlers: DragHandlers): Promise<() => void> {
  const stop = await Promise.all([
    listen<{ paths: string[] }>(TauriEvent.DRAG_ENTER, handlers.over),
    listen(TauriEvent.DRAG_LEAVE, handlers.leave),
    listen<{ paths: string[] }>(TauriEvent.DRAG_DROP, ({ payload }) =>
      handlers.drop(payload.paths),
    ),
  ]);
  return () => stop.forEach((unlisten) => unlisten());
}
