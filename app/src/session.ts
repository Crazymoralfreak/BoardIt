import { api, type ConnInfo, type ConnectRequest, type TermEvent } from "./api";
import { currentLanguage, translate } from "./i18n/translate";

/**
 * A live connection: keeps terminal output in a bounded backlog so a view that
 * mounts later (or re-mounts) shows what already happened.
 */
/** Connection id of the board without hardware (see `gpio::VIRTUAL` in the backend). */
export const VIRTUAL_ID = 2 ** 50;
export const VIRTUAL_PROFILE = "virtual";

export class Session {
  info!: ConnInfo;
  state: "open" | "closed" = "open";
  exitCode: number | null = null;
  /** The user rebooted the board: reconnect by itself when it is back. */
  expectReboot = false;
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

  /** The board without hardware: only its GPIO view works. */
  static virtual(title: string): Session {
    const s = new Session({ cols: 80, rows: 24 });
    s.info = {
      id: VIRTUAL_ID,
      profileId: VIRTUAL_PROFILE,
      title,
      address: "",
      user: "",
      hostKey: "",
      keyInstalled: false,
      connectMs: 0,
    };
    return s;
  }

  get isVirtual() {
    return this.info.id === VIRTUAL_ID;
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

  /** New output only (no backlog), for recordings. */
  tap(fn: (data: string) => void): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  markReboot() {
    this.expectReboot = true;
  }

  onStateChange(fn: () => void): () => void {
    this.stateListeners.add(fn);
    return () => this.stateListeners.delete(fn);
  }

  async close() {
    if (this.state === "open" && !this.isVirtual) await api.disconnect(this.info.id);
    this.state = "closed";
  }
}
