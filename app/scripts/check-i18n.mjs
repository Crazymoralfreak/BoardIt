/* global URL, console, process */
// Every dictionary must have exactly the keys and the `{placeholders}` of `ru.json`.
import { readFileSync } from "node:fs";

const load = (lang) =>
  JSON.parse(readFileSync(new URL(`../src/i18n/${lang}.json`, import.meta.url), "utf8"));

function leaves(node, prefix = "", out = new Map()) {
  for (const [key, value] of Object.entries(node)) {
    const path = prefix ? `${prefix}.${key}` : key;
    if (typeof value === "string") out.set(path, value);
    else leaves(value, path, out);
  }
  return out;
}

const placeholders = (text) =>
  [...text.matchAll(/\{(\w+)\}/g)]
    .map((m) => m[1])
    .sort()
    .join(",");

const master = leaves(load("ru"));
let problems = 0;
for (const lang of ["en"]) {
  const other = leaves(load(lang));
  for (const [key, text] of master) {
    if (!other.has(key)) {
      console.error(`${lang}: missing ${key}`);
      problems++;
    } else if (placeholders(other.get(key)) !== placeholders(text)) {
      console.error(`${lang}: placeholders differ in ${key}`);
      problems++;
    }
  }
  for (const key of other.keys()) {
    if (!master.has(key)) {
      console.error(`${lang}: extra ${key}`);
      problems++;
    }
  }
}
if (problems) process.exit(1);
console.log(`i18n ok: ${master.size} keys`);
