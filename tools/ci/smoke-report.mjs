// Prints the smoke test report as a list and adds it to the job summary.
// Exit code 1 when the report says something failed.
import { appendFileSync, readFileSync } from "node:fs";

const line = readFileSync(process.argv[2], "utf8").trim();
const report = JSON.parse(line.replace(/^BOARDIT_SMOKE /, ""));
const rows = (report.checks ?? []).map(
  (c) => `${c.ok ? "✅" : "❌"} ${c.name}${c.ok ? "" : ` — ${c.error ?? "failed"}`}`,
);
if (report.error) rows.unshift(`❌ ${report.error}`);
const text = [
  `### Launch check: BoardIt ${report.version ?? ""} on ${report.os ?? process.platform}`,
  "",
  ...rows.map((r) => `- ${r}`),
  "",
].join("\n");
console.log(text);
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, text + "\n");
process.exit(report.ok === true ? 0 : 1);
