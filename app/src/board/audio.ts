import { invoke } from "@tauri-apps/api/core";
import { boardApi, type StreamMsg } from "./api";

const RATE = 24000;

function b64ToBytes(s: string): Uint8Array {
  const bin = atob(s);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}
function bytesToB64(b: Uint8Array): string {
  let s = "";
  for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode(...b.subarray(i, i + 0x8000));
  return btoa(s);
}

/** The board's desktop sound, played here. Returns a stop function. */
export async function listen(
  id: number,
  onEnd: (error: string | null) => void,
): Promise<() => void> {
  const ctx = new AudioContext({ sampleRate: RATE });
  let next = 0;
  const on = (m: StreamMsg) => {
    if (m.type === "pcm") {
      const bytes = b64ToBytes(m.data);
      const pcm = new Int16Array(bytes.buffer, bytes.byteOffset, bytes.byteLength >> 1);
      const buf = ctx.createBuffer(1, pcm.length, RATE);
      const ch = buf.getChannelData(0);
      for (let i = 0; i < pcm.length; i++) ch[i] = pcm[i] / 32768;
      const src = ctx.createBufferSource();
      src.buffer = buf;
      src.connect(ctx.destination);
      // Small cushion against network jitter; drop the backlog if we fell far behind.
      const now = ctx.currentTime;
      if (next < now + 0.03 || next > now + 0.6) next = now + 0.12;
      src.start(next);
      next += buf.duration;
    }
    if (m.type === "end") {
      void ctx.close();
      onEnd(m.code === 0 || m.code === null ? null : (m.error ?? `exit ${m.code}`));
    }
  };
  const task = await boardApi.stream(id, "audio.listen", {}, on);
  return () => {
    void boardApi.stop(id, task).catch(() => {});
    void ctx.close().catch(() => {});
  };
}

/** This computer's microphone, played on the board. `task` comes from the `audio.speak` stream. */
export async function speak(id: number, task: number): Promise<() => void> {
  const media = await navigator.mediaDevices.getUserMedia({
    audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true },
  });
  const ctx = new AudioContext({ sampleRate: RATE });
  const src = ctx.createMediaStreamSource(media);
  // ScriptProcessor is old but needs no separate worklet file; 2048 samples ≈ 85 ms.
  const proc = ctx.createScriptProcessor(2048, 1, 1);
  proc.onaudioprocess = (e) => {
    const f = e.inputBuffer.getChannelData(0);
    const pcm = new Int16Array(f.length);
    for (let i = 0; i < f.length; i++) pcm[i] = Math.max(-1, Math.min(1, f[i])) * 0x7fff;
    void invoke("task_write", { id, task, data: bytesToB64(new Uint8Array(pcm.buffer)) }).catch(
      () => {},
    );
  };
  src.connect(proc);
  proc.connect(ctx.destination);
  return () => {
    proc.disconnect();
    src.disconnect();
    for (const tr of media.getTracks()) tr.stop();
    void ctx.close().catch(() => {});
    void boardApi.stop(id, task).catch(() => {});
  };
}
