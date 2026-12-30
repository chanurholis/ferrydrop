/** What the user is about to send. */
export class Draft {
  kind = $state<"files" | "text">("files");
  files = $state<string[]>([]);
  text = $state("");
  /** Goes up whenever the user changes something. */
  revision = $state(0);

  /** The transfer that carries this draft. It stays here until it arrives, so it can be sent again. */
  #sent: { transfer: string; kind: "files" | "text" } | null = null;

  get isEmpty(): boolean {
    return this.kind === "files" ? this.files.length === 0 : this.text.trim() === "";
  }

  addFiles(paths: string[]): void {
    this.kind = "files";
    this.files = [...new Set([...this.files, ...paths])];
    this.changed();
  }

  setText(text: string): void {
    this.kind = "text";
    this.text = text;
    this.changed();
  }

  removeFile(path: string): void {
    this.files = this.files.filter((file) => file !== path);
    this.changed();
  }

  removeAllFiles(): void {
    this.files = [];
    this.changed();
  }

  changed(): void {
    this.revision += 1;
    this.#sent = null;
  }

  sentAs(transfer: string): void {
    this.#sent = { transfer, kind: this.kind };
  }

  /**
   * Removes the content after it arrived, unless the user changed it in the meantime. Returns the
   * removed files.
   */
  arrived(transfer: string): string[] {
    if (this.#sent?.transfer !== transfer) {
      return [];
    }
    const files = this.#sent.kind === "files" ? this.files : [];
    if (this.#sent.kind === "files") {
      this.files = [];
    } else {
      this.text = "";
    }
    this.#sent = null;
    return files;
  }
}
