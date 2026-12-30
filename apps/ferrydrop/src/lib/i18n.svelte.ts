import en from "./messages/en.json";
import id from "./messages/id.json";
import idProblems from "./messages/problems.id.json";
import type { LanguageCode, Problem, ProblemKind } from "./types";

export type MessageKey = keyof typeof en;
type Values = Record<string, string | number>;

const messages: Record<LanguageCode, Record<MessageKey, string>> = { en, id };

/** Problems already have an explanation in English. */
const problems: Record<Exclude<LanguageCode, "en">, Record<ProblemKind, string>> = {
  id: idProblems,
};

let current = $state<LanguageCode>("en");

/** The language of the interface. */
export function language(): LanguageCode {
  return current;
}

/** Changes the language. The whole window follows. */
export function useLanguage(code: LanguageCode): void {
  current = code;
}

/** Returns a text in the language of the user, and fills in values such as `{name}`. */
export function t(key: MessageKey, values: Values = {}): string {
  return fill(messages[current][key], values);
}

/** Returns "1 file" or "2 files". */
export function countFiles(count: number): string {
  const isOne = new Intl.PluralRules(current).select(count) === "one";
  return t(isOne ? "files.one" : "files.other", { count });
}

/** Explains why something did not work. Commands fail with a `Problem`. */
export function explain(error: unknown): string {
  if (!isProblem(error)) {
    return String(error);
  }
  return current === "en"
    ? error.message
    : fill(problems[current][error.kind], { detail: error.detail });
}

function isProblem(error: unknown): error is Problem {
  return typeof error === "object" && error !== null && "kind" in error && "detail" in error;
}

function fill(text: string, values: Values): string {
  return text.replace(/\{(\w+)\}/g, (_, name: string) => String(values[name] ?? ""));
}
