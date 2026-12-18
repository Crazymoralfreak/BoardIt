import { Channel, invoke } from "@tauri-apps/api/core";
import { currentLanguage, type Language } from "./i18n/translate";
import type { BoardProfile } from "./boardProfile";

export type SshStatus = "unknown" | "available" | "disabled" | "auth_required";

export interface Device {
  id: { kind: "mac" | "host"; value: string };
  hostname: string | null;
  model: string | null;
  addresses: string[];
  mac: string | null;
  sources: string[];
  ssh: SshStatus;
  ssh_banner: string | null;
  is_raspberry_pi: boolean;
  services: string[];
  last_seen_ms: number | null;
}

export interface Profile {
  id: string;
  name: string;
  host: string;
  port: number;
  user: string;
  identity_files: string[];
  host_key_alias: string | null;
  ssh_alias: string | null;
  source: "ssh_config" | "manual" | "discovered";
  mac: string | null;
  last_address: string | null;
  last_connected_ms: number | null;
  board?: BoardProfile | null;
}

export interface UiError {
  kind: string;
  message: string;
}

export function errorOf(e: unknown): UiError {
  if (e && typeof e === "object" && "kind" in e && "message" in e) return e as UiError;
  return { kind: "unknown", message: String(e) };
}

export interface AppInfo {
  version: string;
  language: Language;
  systemLanguage: Language;
  platform: "windows" | "macos" | "linux";
  logDir: string | null;
  dataDir: string;
}

export type Theme = "system" | "light" | "dark";
export type Accent = "raspberry" | "emerald" | "blue" | "violet" | "amber" | "graphite";
export const ACCENTS: Accent[] = ["raspberry", "emerald", "blue", "violet", "amber", "graphite"];

export interface Settings {
  language: "" | Language;
  theme: Theme;
  accent: Accent;
  uiScale: number;
  closeToTray: boolean;
  startMinimized: boolean;
  autostart: boolean;
  checkUpdates: boolean;
  updateChannel: "stable" | "beta";
  seenVersion: string;
  skippedVersion: string;
  windowRemembered: boolean;
  windowWidth: number;
  windowHeight: number;
  windowX: number;
  windowY: number;
  windowMaximized: boolean;
  agents: AgentSettings;
  alerts: AlertSettings;
  assistant: AssistantSettings;
  terminalTmux: boolean;
  gpioApi: boolean;
  gpioApiPort: number;
  integrations: {
    mqtt: {
      enabled: boolean;
      host: string;
      port: number;
      user: string;
      prefix: string;
      discovery: boolean;
    };
    telegram: { enabled: boolean; chatId: string; alerts: boolean; allowReboot: boolean };
  };
  discoverAllHosts: boolean;
}

export interface AssistantSettings {
  baseUrl: string;
  model: string;
}

export interface AgentSettings {
  enabled: boolean;
  /** Profile ids an agent may use; empty: every saved board. */
  boards: string[];
  allowCommands: boolean;
  allowFileWrite: boolean;
  allowGpioWrite: boolean;
}

export interface AgentLogEntry {
  atMs: number;
  client: string;
  tool: string;
  board: string;
  outcome: "ok" | "error" | "denied" | "off";
  detail: string;
}

export interface AgentAsk {
  id: number;
  client: string;
  tool: string;
  board: string;
  summary: string;
  timeoutS: number;
}

export type UpdateState =
  "idle" | "checking" | "upToDate" | "available" | "downloading" | "installing" | "failed";

export interface UpdateStatus {
  state: UpdateState;
  version: string | null;
  notes: string | null;
  downloaded: number;
  total: number;
  portable: boolean;
  error: string | null;
}

export type DiscEvent =
  | { kind: "upsert"; key: string; device: Device }
  | { kind: "lost"; key: string }
  | { kind: "scanDone" };

export type TermEvent = { kind: "data"; data: string } | { kind: "exit"; code: number | null };

export interface AlertSettings {
  enabled: boolean;
  tempC: number;
  underVoltage: boolean;
  offline: boolean;
}

/** One telemetry history point (unix seconds). */
export interface Sample {
  t: number;
  temp?: number;
  cpu?: number;
  mem?: number;
  freq?: number;
  uv?: boolean;
  thr?: boolean;
}

export interface ConnectRequest {
  profileId?: string;
  host?: string;
  user?: string;
  port?: number;
  addrs?: string[];
  mac?: string | null;
  name?: string;
  password?: string;
  acceptNewHostKey?: boolean;
  cols: number;
  rows: number;
}

export interface ConnInfo {
  id: number;
  profileId: string;
  title: string;
  address: string;
  user: string;
  hostKey: string;
  keyInstalled: boolean;
  connectMs: number;
}

export interface Throttled {
  raw: number;
  under_voltage_now: boolean;
  freq_capped_now: boolean;
  throttled_now: boolean;
  soft_temp_limit_now: boolean;
  under_voltage_occurred: boolean;
  freq_capped_occurred: boolean;
  throttled_occurred: boolean;
  soft_temp_limit_occurred: boolean;
}

export interface Telemetry {
  model: string | null;
  os: string | null;
  kernel: string | null;
  arch: string | null;
  hostname: string | null;
  uptime_s: number | null;
  temp_c: number | null;
  throttled: Throttled | null;
  cpu_freq_mhz: number | null;
  cpu_count: number | null;
  cpu_usage_pct: number | null;
  load: [number, number, number] | null;
  mem_total_kb: number | null;
  mem_available_kb: number | null;
  disk_total_kb: number | null;
  disk_used_kb: number | null;
  wifi_signal_dbm: number | null;
  wifi_connection: string | null;
  ip_addresses: string[];
  fan_rpm: number | null;
  board: BoardProfile | null;
  thermal: [string, number][];
  gpu_pct: number | null;
  power_mw: number | null;
  power_mode: string | null;
}

export interface FileEntry {
  name: string;
  path: string;
  is_dir: boolean;
  is_symlink: boolean;
  size: number;
  modified: number | null;
  mode: string;
}

export interface Progress {
  done: number;
  total: number;
}

export interface PhaseProgress extends Progress {
  phase: string;
}

export interface Check {
  id: string;
  title: string;
  status: "ok" | "warn" | "fail" | "skip";
  detail: string;
}

export interface DiagResult {
  report: {
    checks: Check[];
    diagnosis: { kind: string; title: string; explanation: string; solutions: string[] };
  };
  text: string;
  textMasked: string;
}

export interface OsImage {
  name: string;
  description: string;
  url: string;
  release_date: string;
  download_size: number;
  extract_size: number;
  extract_sha256: string;
  devices: string[];
  format: "cloud_init" | "custom_toml" | null;
}

export interface DiskView {
  device: string;
  name: string;
  size: number;
  bus: string;
  removable: boolean;
  system: boolean;
  mounts: string[];
  refusal: string | null;
  token: string;
}

export interface Bootfs {
  path: string;
  format: "cloud_init" | "custom_toml";
  configured: boolean;
}

export interface BoardSettings {
  hostname: string;
  username: string;
  password: string | null;
  ssh_keys: string[];
  ssh_password_auth: boolean;
  wifi: { ssid: string; password: string; hidden: boolean; country: string } | null;
  timezone: string | null;
  keymap: string | null;
  usb_gadget: boolean;
}

function channel<T>(on: (v: T) => void): Channel<T> {
  const ch = new Channel<T>();
  ch.onmessage = on;
  return ch;
}

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  history: (profileId: string, seconds: number, points: number) =>
    invoke<Sample[]>("history", { profileId, seconds, points }),
  /** Save bytes made in the page to a file the user picked. */
  localWrite: (path: string, data: Uint8Array) =>
    invoke<void>("local_write", data, { headers: { "x-path": encodeURIComponent(path) } }),
  localRead: (path: string) =>
    invoke<ArrayBuffer>("local_read", { path }).then((b) => new Uint8Array(b)),
  settingsGet: () => invoke<Settings>("settings_get"),
  settingsSet: (settings: Settings) => invoke<Settings>("settings_set", { settings }),
  zoomStep: (direction: -1 | 0 | 1) => invoke<number>("zoom_step", { direction }),
  changelog: () => invoke<string>("changelog"),
  revealLogs: () => invoke<void>("reveal_logs"),
  revealData: () => invoke<void>("reveal_data"),
  docGet: <T>(name: string) => invoke<T | null>("doc_get", { name }),
  docSet: (name: string, value: unknown) => invoke<void>("doc_set", { name, value }),
  saveText: (path: string, text: string) => invoke<void>("save_text", { path, text }),
  agentAnswer: (id: number, allowed: boolean) => invoke<void>("agent_answer", { id, allowed }),
  agentJournal: (limit?: number) => invoke<AgentLogEntry[]>("agent_journal", { limit }),
  agentJournalClear: () => invoke<void>("agent_journal_clear"),
  agentClientConfig: () => invoke<string>("agent_client_config"),
  updateStatus: () => invoke<UpdateStatus>("update_status"),
  updateCheck: () => invoke<void>("update_check"),
  updateInstall: () => invoke<void>("update_install"),
  updateSkip: (version: string) => invoke<void>("update_skip", { version }),
  discoveryStart: (on: (e: DiscEvent) => void) =>
    invoke<void>("discovery_start", { onEvent: channel(on) }),
  rescan: () => invoke<void>("discovery_rescan"),
  profiles: () => invoke<Profile[]>("profiles_list"),
  saveProfile: (profile: Profile) => invoke<void>("profile_save", { profile }),
  deleteProfile: (id: string) => invoke<void>("profile_delete", { id }),
  connect: (req: ConnectRequest, on: (e: TermEvent) => void) =>
    invoke<ConnInfo>("connect", { req, onTerm: channel(on) }),
  termWrite: (id: number, data: string) => invoke<void>("term_write", { id, data }),
  termResize: (id: number, cols: number, rows: number) =>
    invoke<void>("term_resize", { id, cols, rows }),
  disconnect: (id: number) => invoke<void>("disconnect", { id }),
  desktopStart: (id: number, output?: string) =>
    invoke<{ url: string; password: string | null }>("desktop_start", {
      id,
      output: output ?? null,
    }),
  desktopStop: (id: number) => invoke<void>("desktop_stop", { id }),
  telemetry: (id: number) => invoke<Telemetry>("telemetry", { id }),
  filesHome: (id: number) => invoke<string>("files_home", { id }),
  filesList: (id: number, path: string) => invoke<FileEntry[]>("files_list", { id, path }),
  download: (id: number, remote: string, local: string, on: (p: Progress) => void) =>
    invoke<number>("files_download", { id, remote, local, onProgress: channel(on) }),
  readText: (id: number, path: string) => invoke<string>("files_read_text", { id, path }),
  writeText: (id: number, path: string, text: string) =>
    invoke<void>("files_write_text", { id, path, text }),
  upload: (id: number, local: string, remote: string, on: (p: Progress) => void) =>
    invoke<number>("files_upload", { id, local, remote, onProgress: channel(on) }),
  mkdir: (id: number, path: string) => invoke<void>("files_mkdir", { id, path }),
  remove: (id: number, path: string) => invoke<void>("files_remove", { id, path }),
  rename: (id: number, from: string, to: string) => invoke<void>("files_rename", { id, from, to }),
  diag: (input: string) => invoke<DiagResult>("diag_run", { input }),
  provisionDefaults: () => invoke<{ publicKey: string; username: string }>("provision_defaults"),
  images: (device: string) => invoke<OsImage[]>("provision_images", { device }),
  disks: () => invoke<DiskView[]>("provision_disks"),
  bootfs: () => invoke<Bootfs[]>("provision_bootfs"),
  configure: (dir: string, settings: BoardSettings) =>
    invoke<Bootfs>("provision_configure", { dir, settings }),
  downloadImage: (image: OsImage, on: (p: PhaseProgress) => void) =>
    invoke<string>("provision_download", { image, onProgress: channel(on) }),
  flash: (token: string, imagePath: string, on: (p: PhaseProgress) => void) =>
    invoke<void>("provision_flash", { token, imagePath, onProgress: channel(on) }),
  cancelProvision: () => invoke<void>("provision_cancel"),
  waitForBoard: (hostname: string, timeoutS: number) =>
    invoke<Device | null>("provision_wait", { hostname, timeoutS }),
};

const BYTE_UNITS = {
  ru: ["Б", "КБ", "МБ", "ГБ", "ТБ"],
  en: ["B", "KB", "MB", "GB", "TB"],
};

export function formatBytes(n: number): string {
  const [b, ...units] = BYTE_UNITS[currentLanguage()];
  if (n < 1024) return `${n} ${b}`;
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(v < 10 ? 1 : 0)} ${units[i]}`;
}

export function deviceName(d: Device): string {
  return d.hostname?.replace(/\.local$/, "") ?? d.addresses[0] ?? d.id.value;
}

/** Does a saved profile point at this discovered device? */
export function profileMatches(p: Profile, d: Device): boolean {
  if (p.mac && d.mac && p.mac.toLowerCase() === d.mac.toLowerCase()) return true;
  const host = p.host.replace(/\.local$/, "").toLowerCase();
  if (d.hostname && d.hostname.replace(/\.local$/, "").toLowerCase() === host) return true;
  return d.addresses.includes(p.host) || (!!p.last_address && d.addresses.includes(p.last_address));
}
