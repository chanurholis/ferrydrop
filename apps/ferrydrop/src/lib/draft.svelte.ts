/** What the user is about to send. */
export class Draft {
  kind = $state<"files" | "text">("files");
  files = $state<string[]>([]);
  text = $state("");
  pin = $state("");

  /** The transfer that carries this draft. It stays here until it arrives, so it can be sent again. */
  #transfer: string | null = null;

  get isEmpty(): boolean {
    return this.kind === "files" ? this.files.length === 0 : this.text.trim() === "";
  }

  addFiles(paths: string[]): void {
    this.kind = "files";
    this.files = [...new Set([...this.files, ...paths])];
    this.changed();
  }

  removeFile(path: string): void {
    this.files = this.files.filter((file) => file !== path);
    this.changed();
  }

  changed(): void {
    this.#transfer = null;
  }

  sentAs(transfer: string): void {
    this.#transfer = transfer;
  }

  /** Removes the content after it arrived, unless the user changed it in the meantime. */
  arrived(transfer: string): void {
    if (this.#transfer !== transfer) {
      return;
    }
    this.files = [];
    this.text = "";
    this.pin = "";
    this.#transfer = null;
  }
}
