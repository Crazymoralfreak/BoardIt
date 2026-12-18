// Blink GPIO17 of a board from Node.js (18+) through BoardIt's local GPIO API.
// BOARDIT_TOKEN=... node blink.mjs [board]   — board: "virtual" (default), a name or an id.
// Unlock control in the board's GPIO tab first; the output turns off by itself 30 s after this stops.

const token = process.env.BOARDIT_TOKEN;
const want = process.argv[2] ?? "virtual";
const call = async (body) => {
  const r = await fetch("http://127.0.0.1:8765/call", {
    method: "POST",
    headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  const v = await r.json();
  if (!v.ok) throw new Error(v.error);
  return v;
};

const { boards } = await call({ op: "boards" });
const board = boards.find((b) => String(b.board) === want || b.title === want || b.profileId === want);
if (!board) throw new Error(`no board ${want}; connected: ${boards.map((b) => b.title).join(", ")}`);
const gpio = (request) => call({ op: "gpio", board: board.board, request });

await gpio({ op: "output", pin: 17, value: 0, timeout: 30 });
for (let i = 0; i < 10; i++) {
  await gpio({ op: "write", pin: 17, value: i % 2 ? 0 : 1 });
  await new Promise((r) => setTimeout(r, 500));
}
await gpio({ op: "release", pin: 17 });
console.log("done");
