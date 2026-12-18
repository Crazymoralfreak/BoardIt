/** What a board is and can do (mirrors `boardit_core::board`). */

export type PiModel =
  "pi5" | "pi500" | "cm5" | "pi4" | "pi400" | "cm4" | "pi3" | "zero2W" | "other";
export type EspChip =
  "esp32" | "esp32S2" | "esp32S3" | "esp32C3" | "esp32C6" | "esp32H2" | "esp8266" | "other";
export type GpioLayout = "piRp1" | "piBcm" | "piCompatible" | "esp32" | "esp32S3" | "esp32C3";

export type BoardFamily =
  | { kind: "raspberryPi"; model: PiModel }
  | { kind: "jetson"; model: string }
  | { kind: "sbc"; vendor: string; model: string }
  | { kind: "esp"; chip: EspChip }
  | { kind: "linux" };

export interface Capabilities {
  ssh: boolean;
  gpio: GpioLayout | null;
  raspiConfig: boolean;
  vcgencmd: boolean;
  pmicPower: boolean;
  rtc: boolean;
  pi5Fan: boolean;
  rpiEeprom: boolean;
  pcie: boolean;
  rpicam: boolean;
  hatEeprom: boolean;
  labwc: boolean;
  wayland: boolean;
  x11: boolean;
  tegrastats: boolean;
  nvpmodel: boolean;
  docker: boolean;
  micropython: boolean;
  serial: boolean;
}

export interface BoardProfile {
  family: BoardFamily;
  label: string;
  capabilities: Capabilities;
}

export type Cap = keyof Capabilities;

export const isPi = (b: BoardProfile | null | undefined) => b?.family.kind === "raspberryPi";
export const piModel = (b: BoardProfile | null | undefined): PiModel | null =>
  b?.family.kind === "raspberryPi" ? b.family.model : null;
/** Pi 5 family: RP1, PMIC, fan header, RTC, PCIe. */
export const isPi5Family = (b: BoardProfile | null | undefined) =>
  ["pi5", "pi500", "cm5"].includes(piModel(b) ?? "");

/** Short icon for lists. */
export function boardIcon(b: BoardProfile | null | undefined): string {
  switch (b?.family.kind) {
    case "raspberryPi":
      return "π";
    case "jetson":
      return "◆";
    case "sbc":
      return "▦";
    case "esp":
      return "⌁";
    case "linux":
      return "🐧";
    default:
      return "○";
  }
}

const base: Capabilities = {
  ssh: true,
  gpio: null,
  raspiConfig: false,
  vcgencmd: false,
  pmicPower: false,
  rtc: false,
  pi5Fan: false,
  rpiEeprom: false,
  pcie: false,
  rpicam: false,
  hatEeprom: false,
  labwc: false,
  wayland: false,
  x11: false,
  tegrastats: false,
  nvpmodel: false,
  docker: false,
  micropython: false,
  serial: false,
};

/** Models the virtual board can pretend to be. */
export const VIRTUAL_MODELS: { id: string; profile: BoardProfile }[] = [
  {
    id: "pi5",
    profile: {
      family: { kind: "raspberryPi", model: "pi5" },
      label: "Raspberry Pi 5",
      capabilities: {
        ...base,
        gpio: "piRp1",
        raspiConfig: true,
        vcgencmd: true,
        pmicPower: true,
        rtc: true,
        pi5Fan: true,
        rpiEeprom: true,
        pcie: true,
      },
    },
  },
  {
    id: "pi4",
    profile: {
      family: { kind: "raspberryPi", model: "pi4" },
      label: "Raspberry Pi 4",
      capabilities: { ...base, gpio: "piBcm", raspiConfig: true, vcgencmd: true, rpiEeprom: true },
    },
  },
  {
    id: "zero2W",
    profile: {
      family: { kind: "raspberryPi", model: "zero2W" },
      label: "Raspberry Pi Zero 2 W",
      capabilities: { ...base, gpio: "piBcm", raspiConfig: true, vcgencmd: true },
    },
  },
  {
    id: "jetson",
    profile: {
      family: { kind: "jetson", model: "Jetson Orin Nano" },
      label: "Jetson Orin Nano",
      capabilities: {
        ...base,
        gpio: "piCompatible",
        tegrastats: true,
        nvpmodel: true,
        docker: true,
        x11: true,
      },
    },
  },
  {
    id: "orangepi5",
    profile: {
      family: { kind: "sbc", vendor: "Orange Pi", model: "Orange Pi 5" },
      label: "Orange Pi 5",
      capabilities: { ...base, gpio: "piCompatible" },
    },
  },
  {
    id: "esp32",
    profile: {
      family: { kind: "esp", chip: "esp32" },
      label: "ESP32",
      capabilities: { ...base, ssh: false, gpio: "esp32", micropython: true, serial: true },
    },
  },
  {
    id: "linux",
    profile: { family: { kind: "linux" }, label: "Linux", capabilities: { ...base } },
  },
];
