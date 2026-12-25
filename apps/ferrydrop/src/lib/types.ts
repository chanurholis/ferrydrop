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

export interface Offer {
  id: string;
  sender: Sender;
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
  error: string | null;
}

export type CoreEvent =
  | { event: "devices"; devices: Device[] }
  | { event: "offer"; offer: Offer }
  | { event: "offer_withdrawn"; id: string }
  | { event: "message"; sender: Sender; text: string }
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
}

export interface Overview {
  settings: Settings;
  port: number;
  devices: Device[];
}
