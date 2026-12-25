// These types mirror `ferrydrop-core` and the commands in `src-tauri/src/commands.rs`.

export type DeviceKind = "phone" | "computer" | "browser" | "server";

export interface Device {
  id: string;
  name: string;
  kind: DeviceKind;
  model: string | null;
  address: string;
}

export interface Sender {
  name: string;
  id: string | null;
  address: string;
}

export interface OfferedFile {
  name: string;
  size: number;
}

/** Whether the user trusts a device. "changed" is another device with the name of a trusted one. */
export type Trust = "trusted" | "unknown" | "changed";

export interface TrustedDevice {
  id: string;
  name: string;
}

export interface Offer {
  id: string;
  sender: Sender;
  trust: Trust;
  files: OfferedFile[];
  total_bytes: number;
}

export type TransferState = "waiting" | "running" | "done" | "refused" | "cancelled" | "failed";

export interface Transfer {
  id: string;
  direction: "send" | "receive";
  peer: string;
  state: TransferState;
  is_text: boolean;
  files_total: number;
  files_done: number;
  bytes_total: number;
  bytes_done: number;
  bytes_per_second: number;
  saved: string[];
  error: Problem | null;
}

/** Why something did not work. */
export interface Problem {
  kind: ProblemKind;
  /** What it is about, such as the name of a file. Often empty. */
  detail: string;
  /** The explanation in English. */
  message: string;
}

export type ProblemKind =
  | "bad_answer"
  | "bad_identity"
  | "bad_settings"
  | "busy"
  | "cancelled"
  | "cannot_open"
  | "cannot_read"
  | "cannot_save"
  | "connection_failed"
  | "damaged"
  | "device_gone"
  | "disk_full"
  | "hidden"
  | "incomplete"
  | "invalid_address"
  | "invalid_port"
  | "name_missing"
  | "no_answer"
  | "no_network"
  | "no_network_permission"
  | "not_a_folder"
  | "not_a_web_link"
  | "not_ready"
  | "nothing_to_send"
  | "other"
  | "pin_needed"
  | "port_unavailable"
  | "silent"
  | "this_device"
  | "too_long"
  | "too_many_attempts"
  | "too_many_files"
  | "unreachable"
  | "wrong_pin";

export type CoreEvent =
  | { event: "devices"; devices: Device[] }
  | { event: "offer"; offer: Offer }
  | { event: "offer_withdrawn"; id: string }
  | { event: "message"; sender: Sender; trust: Trust; text: string }
  | { event: "transfer"; transfer: Transfer }
  | { event: "sharing_ended"; reason: SharingEnd };

export type SharingEnd = "stopped" | "unused" | "wrong_pin";

/** A link to the page for browsers. */
export interface Link {
  url: string;
  /** An image in the SVG format. */
  qr_code: string;
}

export interface Settings {
  device_name: string;
  download_dir: string;
  port: number;
  keep_running: boolean;
  visible: boolean;
  language: Language;
}

/** The choice of the user. */
export type Language = "system" | "english" | "indonesian";

/** A language that the app is translated to. */
export type LanguageCode = "en" | "id";

export interface Overview {
  settings: Settings;
  /** `null` while this device is hidden. */
  port: number | null;
  devices: Device[];
  trusted: TrustedDevice[];
  has_share_sheet: boolean;
  is_phone: boolean;
  /** The language in use. */
  language: LanguageCode;
}

/** What another app opened with this one. */
export interface Opened {
  files: string[];
  text: string | null;
  /** Why something could not be opened. */
  error: string | null;
}
