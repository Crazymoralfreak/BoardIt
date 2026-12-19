#!/usr/bin/env node
// Rewrites the download links in a release's latest.json to the plain file links
// (github.com/<repo>/releases/download/<tag>/<file>).
//
// tauri-action v1 writes GitHub API links (api.github.com/repos/<repo>/releases/assets/<id>).
// The app's updater fetches those without signing in, and GitHub allows such clients only
// 60 API requests an hour per address: past that every update fails with "403 Forbidden".
// Plain file links have no such limit.
//
// Usage: node tools/ci/updater-links.mjs <latest.json> <assets.json> <repo> <tag>
//   assets.json: [{ "id": 123, "name": "BoardIt_0.1.2_x64-setup.exe" }, …] (from the releases API)
// Writes latest.json in place; fails if a link names a file the release does not have.
import { readFileSync, writeFileSync } from "node:fs";

export function plainLinks(manifest, assets, repo, tag) {
  const names = new Map(assets.map((a) => [String(a.id), a.name]));
  const base = `https://github.com/${repo}/releases/download/${tag}/`;
  for (const [platform, entry] of Object.entries(manifest.platforms ?? {})) {
    if (!entry.url.includes("/releases/assets/")) continue;
    const id = entry.url.split("/").pop();
    const name = names.get(id);
    if (!name) throw new Error(`${platform}: no release file with id ${id}`);
    entry.url = base + encodeURIComponent(name);
  }
  return manifest;
}

if (process.argv[1]?.endsWith("updater-links.mjs")) {
  const [file, assetsFile, repo, tag] = process.argv.slice(2);
  if (!tag) {
    console.error(
      "usage: updater-links.mjs <latest.json> <assets.json> <repo> <tag>",
    );
    process.exit(2);
  }
  const manifest = JSON.parse(readFileSync(file, "utf8"));
  const assets = JSON.parse(readFileSync(assetsFile, "utf8"));
  plainLinks(manifest, assets, repo, tag);
  writeFileSync(file, JSON.stringify(manifest, null, 2) + "\n");
  for (const [platform, entry] of Object.entries(manifest.platforms))
    console.log(`${platform}\t${entry.url}`);
}
