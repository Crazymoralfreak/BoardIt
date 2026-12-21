import { Channel, invoke } from "@tauri-apps/api/core";

export type EspChip =
  "esp32" | "esp32S2" | "esp32S3" | "esp32C3" | "esp32C6" | "esp32H2" | "esp8266" | "other";

export const CHIP_LABEL: Record<EspChip, string> = {
  esp32: "ESP32",
  esp32S2: "ESP32-S2",
  esp32S3: "ESP32-S3",
  esp32C3: "ESP32-C3",
  esp32C6: "ESP32-C6",
  esp32H2: "ESP32-H2",
  esp8266: "ESP8266",
  other: "ESP",
};

export interface EspPort {
  name: string;
  vid: number | null;
  pid: number | null;
  product: string | null;
  /** The USB serial number: the MAC on an ESP's own USB, often missing or a placeholder. */
  serial: string | null;
  adapter: "espressifUsb" | "cp210x" | "ch34x" | "ftdi" | "raspberryPi" | "other";
  certain: boolean;
}
/** An ESP the user keeps: remembered by MAC (`id`), found again on any port. */
export interface SavedEsp {
  id: string;
  name: string;
  chip: EspChip;
  flashBytes: number;
  usbSerials: string[];
  /** Port names it was seen on, newest first. */
  ports: string[];
  hosts: string[];
  addedMs: number;
}
export type SavedEdit =
  | { kind: "rename"; name: string }
  | { kind: "attachPort"; port: string }
  | { kind: "addHost"; host: string }
  | { kind: "forget" };
export interface NetDevice {
  name: string;
  host: string;
  addresses: string[];
  port: number;
  kind: "esphome" | "arduinoOta" | "tasmota";
  txt: Record<string, string>;
}
export interface ChipInfo {
  chip: EspChip;
  name: string;
  revision: string | null;
  flashBytes: number;
  crystal: string;
  features: string[];
  mac: string | null;
}
export interface Identity {
  platform: string;
  machine: string;
  release: string;
  chip: EspChip;
}
export interface Entry {
  name: string;
  dir: boolean;
  size: number;
}
export type Role = "free" | "strapping" | "flash" | "inputOnly" | "usb" | "console";
export interface EspPin {
  gpio: number;
  role: Role;
  note: string;
}
export interface ImageInfo {
  size: number;
  chip: EspChip | null;
  suggested: number;
}
export type FlashProgress =
  | { kind: "stage"; step: "chip" | "download" | "erase" | "write" }
  | { kind: "start"; addr: number; total: number }
  | { kind: "step"; done: number }
  | { kind: "verifying" }
  | { kind: "done" };
export interface MicroPythonInstalled {
  chip: EspChip;
  /** `ESP32_GENERIC_S3-SPIRAM_OCT` */
  build: string;
  /** `v1.29.0` */
  version: string;
  psramMb: number | null;
}
export interface Crash {
  reason: string;
  addresses: number[];
}
export interface Problem {
  file: string;
  line: number;
  column: number | null;
  error: boolean;
  message: string;
}
export interface Project {
  kind: "arduino" | "platformIo" | null;
  tools: { arduinoCli: string | null; pio: string | null };
}
export type BuildEvent =
  { type: "line"; data: string } | { type: "done"; ok: boolean; problems: Problem[] };
export type SerialEvent = { kind: "data"; data: string } | { kind: "closed"; error: string | null };

function channel<T>(on: (v: T) => void): Channel<T> {
  const ch = new Channel<T>();
  ch.onmessage = on;
  return ch;
}

export const espApi = {
  ports: () => invoke<EspPort[]>("esp_ports"),
  saved: () => invoke<SavedEsp[]>("esp_saved"),
  remember: (
    info: { mac: string; chip: EspChip; flashBytes: number },
    name: string,
    port: string,
  ) => invoke<SavedEsp[]>("esp_saved_remember", { ...info, name, port }),
  editSaved: (id: string, edit: SavedEdit) => invoke<SavedEsp[]>("esp_saved_edit", { id, edit }),
  net: (waitMs = 2500) => invoke<NetDevice[]>("esp_net", { waitMs }),
  open: (port: string, baud: number, on: (e: SerialEvent) => void) =>
    invoke<void>("esp_open", { port, baud, onEvent: channel(on) }),
  send: (port: string, data: string) => invoke<void>("esp_send", { port, data }),
  reset: (port: string) => invoke<void>("esp_reset", { port }),
  /** Restart MicroPython from main.py over its REPL: stop the program (Ctrl-C), leave the raw
   * REPL (Ctrl-B), soft reboot (Ctrl-D). Works on every link, also native USB, where RTS does
   * not reach EN and a line reset does nothing. */
  softReboot: (port: string) => invoke<void>("esp_send", { port, data: "\r\x03\x03\x02\x04" }),
  close: (port: string) => invoke<void>("esp_close", { port }),
  exec: (port: string, code: string) => invoke<string>("esp_exec", { port, code }),
  identify: (port: string) => invoke<Identity>("esp_identify", { port }),
  fsList: (port: string, path: string) => invoke<Entry[]>("esp_fs_list", { port, path }),
  fsRead: (port: string, path: string) => invoke<string>("esp_fs_read", { port, path }),
  fsWrite: (port: string, path: string, text: string) =>
    invoke<void>("esp_fs_write", { port, path, text }),
  fsUpload: (port: string, src: string, path: string) =>
    invoke<void>("esp_fs_upload", { port, src, path }),
  fsDownload: (port: string, path: string, dest: string) =>
    invoke<void>("esp_fs_download", { port, path, dest }),
  fsRemove: (port: string, path: string, dir: boolean) =>
    invoke<void>("esp_fs_remove", { port, path, dir }),
  fsMkdir: (port: string, path: string) => invoke<void>("esp_fs_mkdir", { port, path }),
  pins: (chip: EspChip) => invoke<EspPin[]>("esp_pins", { chip }),
  gpioRead: (port: string, chip: EspChip) =>
    invoke<[number, number][]>("esp_gpio_read", { port, chip }),
  gpioWrite: (port: string, chip: EspChip, gpio: number, level: boolean) =>
    invoke<void>("esp_gpio_write", { port, chip, gpio, level }),
  gpioRelease: (port: string, gpio: number) => invoke<void>("esp_gpio_release", { port, gpio }),
  chip: (port: string) => invoke<ChipInfo>("esp_chip", { port }),
  image: (path: string) => invoke<ImageInfo>("esp_image", { path }),
  flash: (port: string, path: string, addr: number, on: (p: FlashProgress) => void) =>
    invoke<string>("esp_flash", { port, path, addr, onEvent: channel(on) }),
  erase: (port: string) => invoke<void>("esp_erase", { port }),
  /** MicroPython in one step: the official image for the chip, downloaded, erased, written. */
  micropython: (port: string, on: (p: FlashProgress) => void) =>
    invoke<MicroPythonInstalled>("esp_micropython", { port, onEvent: channel(on) }),
  backup: (port: string, dest: string, on: (p: FlashProgress) => void) =>
    invoke<number>("esp_backup", { port, dest, onEvent: channel(on) }),
  crashes: (log: string) => invoke<Crash[]>("esp_crashes", { log }),
  ota: (
    ip: string,
    port: number,
    password: string | null,
    path: string,
    on: (p: { done: number; total: number }) => void,
  ) => invoke<void>("esp_ota", { ip, port, password, path, onEvent: channel(on) }),
  project: (dir: string) => invoke<Project>("esp_project", { dir }),
  build: (
    dir: string,
    fqbn: string | null,
    uploadPort: string | null,
    on: (e: BuildEvent) => void,
  ) => invoke<void>("esp_build", { dir, fqbn, uploadPort, onEvent: channel(on) }),
  /** `arduino-cli core install` / `lib install` on this computer. */
  arduinoInstall: (kind: "core" | "lib", name: string, on: (e: BuildEvent) => void) =>
    invoke<void>("esp_arduino_install", { kind, name, onEvent: channel(on) }),
  /** Writes a file on a MicroPython ESP over WebREPL and restarts its program. */
  webreplPut: (host: string, port: number | null, password: string, path: string, text: string) =>
    invoke<void>("esp_webrepl_put", { host, port, password, path, text }),
};

export const hex = (n: number) => "0x" + n.toString(16);
export const mb = (b: number) => `${(b / 1024 / 1024).toFixed(b >= 1024 * 1024 ? 0 : 2)} MB`;
