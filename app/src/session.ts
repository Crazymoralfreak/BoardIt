import { api, type ConnInfo, type ConnectRequest, type TermEvent } from "./api";
import { currentLanguage, translate } from "./i18n/translate";

/**
 * A live connection: keeps terminal output in a bounded backlog so a view that
 * mounts later (or re-mounts) shows what already happened.
 */
export class Session {
  info!: ConnInfo;
  state: "open" | "closed" = "open";
  exitCode: number | null = null;
  readonly request: ConnectRequest;
  private backlog: string[] = [];
  private backlogSize = 0;
  private listeners = new Set<(data: string) => void>();
  private stateListeners = new Set<() => void>();

  private constructor(request: ConnectRequest) {
    this.request = request;
  }

  static async open(request: ConnectRequest): Promise<Session> {
    const s = new Session(request);
    s.info = await api.connect(request, (e) => s.onEvent(e));
    return s;
  }

  private onEvent(e: TermEvent) {
    if (e.kind === "data") {
      this.backlog.push(e.data);
      this.backlogSize += e.data.length;
      while (this.backlogSize > 200_000 && this.backlog.length > 1) {
        this.backlogSize -= this.backlog.shift()!.length;
      }
      this.listeners.forEach((l) => l(e.data));
    } else {
      this.state = "closed";
      this.exitCode = e.code;
      const lang = currentLanguage();
      const note =
        e.code === null
          ? `\r\n\x1b[33m${translate(lang, "session.lost")}\x1b[0m\r\n`
          : `\r\n\x1b[90m${translate(lang, "session.ended", { code: e.code })}\x1b[0m\r\n`;
      this.listeners.forEach((l) => l(note));
      this.backlog.push(note);
      this.stateListeners.forEach((l) => l());
    }
  }

  subscribe(fn: (data: string) => void): () => void {
    for (const chunk of this.backlog) fn(chunk);
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  onStateChange(fn: () => void): () => void {
    this.stateListeners.add(fn);
    return () => this.stateListeners.delete(fn);
  }

  async close() {
    if (this.state === "open") await api.disconnect(this.info.id);
    this.state = "closed";
  }
}
