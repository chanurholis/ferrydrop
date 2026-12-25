import en from "./messages/en.json";

export type MessageKey = keyof typeof en;
type Values = Record<string, string | number>;

const messages = { en } satisfies Record<string, Record<MessageKey, string>>;

/** The language of the interface. */
export const language: keyof typeof messages = "en";

const plural = new Intl.PluralRules(language);

/** Returns a text in the language of the user, and fills in values such as `{name}`. */
export function t(key: MessageKey, values: Values = {}): string {
  return messages[language][key].replace(/\{(\w+)\}/g, (_, name: string) =>
    String(values[name] ?? ""),
  );
}

/** Returns "1 file" or "2 files". */
export function countFiles(count: number): string {
  return t(plural.select(count) === "one" ? "files.one" : "files.other", { count });
}
