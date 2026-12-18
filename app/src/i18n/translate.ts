// Dictionaries and the lookup of texts in them. `ru.json` defines the key
// set; `en.json` must have exactly the same shape (checked by the compiler
// through `TKey`, by `npm run i18n:check` and by a test of the Rust shell).

import ru from "./ru.json";
import en from "./en.json";

export type Language = "ru" | "en";
type Dictionary = typeof ru;

type LeafKeys<T, Prefix extends string = ""> = T extends string
  ? Prefix
  : {
      [K in keyof T & string]: LeafKeys<T[K], Prefix extends "" ? K : `${Prefix}.${K}`>;
    }[keyof T & string];

/** Every dotted path to a string in the dictionaries, e.g. `"common.cancel"`. */
export type TKey = LeafKeys<Dictionary>;
export type TParams = Record<string, string | number>;

// English must have every Russian key: a missing one fails type checking here.
const dictionaries: Record<Language, Dictionary> = { ru, en };

let current: Language = "ru";

/** The language texts are looked up in when no translator is at hand (formatting helpers). */
export function currentLanguage(): Language {
  return current;
}

export function setCurrentLanguage(language: Language) {
  current = language;
}

function lookup(language: Language, key: string): string | undefined {
  let node: unknown = dictionaries[language];
  for (const part of key.split(".")) {
    if (typeof node !== "object" || node === null) return undefined;
    node = (node as Record<string, unknown>)[part];
  }
  return typeof node === "string" ? node : undefined;
}

/** Puts values into the `{name}` places of a text; a place without a value stays as it is. */
export function fill(template: string, params?: TParams): string {
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in params ? String(params[name]) : match,
  );
}

/** Looks a key up; returns `fallback` (or the key) when it is missing. */
export function translate(
  language: Language,
  key: string,
  params?: TParams,
  fallback?: string,
): string {
  const template = lookup(language, key) ?? lookup("en", key);
  return template === undefined ? (fallback ?? key) : fill(template, params);
}
