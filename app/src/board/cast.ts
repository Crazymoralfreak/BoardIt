/** Terminal recordings in asciicast v2 (https://docs.asciinema.org/manual/asciicast/v2/). */

export interface Cast {
  width: number;
  height: number;
  title?: string;
  events: [number, string][];
}

export function toText(c: Cast, startedAt: number): string {
  const head = JSON.stringify({
    version: 2,
    width: c.width,
    height: c.height,
    timestamp: Math.floor(startedAt / 1000),
    title: c.title,
    env: { TERM: "xterm-256color" },
  });
  return (
    [head, ...c.events.map(([t, d]) => JSON.stringify([Number(t.toFixed(4)), "o", d]))].join("\n") +
    "\n"
  );
}

/** Parse a .cast file; only output events are kept. */
export function parse(text: string): Cast {
  const lines = text.split(/\r?\n/).filter((l) => l.trim());
  if (!lines.length) throw new Error("empty file");
  const head = JSON.parse(lines[0]) as {
    version?: number;
    width?: number;
    height?: number;
    title?: string;
  };
  if (head.version !== 2) throw new Error("not an asciicast v2 file");
  const events: [number, string][] = [];
  for (const l of lines.slice(1)) {
    // A recording cut short (the app closed mid-write) ends with a broken line: skip it.
    let e: [number, string, string];
    try {
      e = JSON.parse(l) as [number, string, string];
    } catch {
      continue;
    }
    if (Array.isArray(e) && e[1] === "o" && typeof e[2] === "string")
      events.push([Number(e[0]), e[2]]);
  }
  return { width: head.width ?? 80, height: head.height ?? 24, title: head.title, events };
}

/** Text to base64 for the save command. */
export function utf8ToB64(s: string): string {
  const b = new TextEncoder().encode(s);
  let out = "";
  for (let i = 0; i < b.length; i += 0x8000)
    out += String.fromCharCode(...b.subarray(i, i + 0x8000));
  return btoa(out);
}
