import type { ReactNode } from "react";
import type { Session } from "./session";
import { isPi, type BoardProfile } from "./boardProfile";
import type { TKey } from "./i18n/translate";
import { TerminalView } from "./components/TerminalView";
import { DesktopView } from "./components/DesktopView";
import { FilesView } from "./components/FilesView";
import { TelemetryView } from "./components/TelemetryView";
import { GpioView } from "./gpio/GpioView";
import { ServicesView } from "./board/ServicesView";
import { PortsView } from "./board/PortsView";
import { CameraView } from "./board/CameraView";
import { SystemView } from "./board/SystemView";
import { SyncView } from "./board/SyncView";
import { SensorsView } from "./board/SensorsView";
import { ConfigView } from "./board/ConfigView";
import { AppsView } from "./board/AppsView";
import { AssistantView } from "./board/AssistantView";
import { PassportView } from "./board/PassportView";
import { McuView } from "./board/McuView";
import { SchedulerView } from "./board/SchedulerView";
import { PluginsView } from "./board/PluginsView";
import { DevView } from "./board/DevView";
import { PeripheralsView } from "./board/PeripheralsView";

export interface ViewProps {
  session: Session;
  /** The pane is on screen and this view is shown. */
  active: boolean;
}

export interface ViewDef {
  id: string;
  label: TKey;
  icon: string;
  render: (p: ViewProps) => ReactNode;
  /** Shown for this board? Without a profile yet every SSH view is shown. */
  when?: (b: BoardProfile) => boolean;
  /** Works on boards reached over a serial port (ESP), not only over SSH. */
  serial?: boolean;
}

/** Every view a pane can show. Later stages add theirs here. */
export const VIEWS: ViewDef[] = [
  { id: "term", label: "views.term", icon: ">_", render: (p) => <TerminalView {...p} /> },
  {
    id: "desk",
    label: "views.desk",
    icon: "▣",
    when: (b) => b.capabilities.wayland || b.capabilities.x11,
    render: (p) => <DesktopView {...p} />,
  },
  {
    id: "files",
    label: "views.files",
    icon: "▤",
    render: (p) => <FilesView session={p.session} />,
  },
  { id: "tele", label: "views.tele", icon: "♥", render: (p) => <TelemetryView {...p} /> },
  {
    id: "gpio",
    label: "views.gpio",
    icon: "⁞",
    when: (b) => b.capabilities.gpio !== null,
    serial: true,
    render: (p) => <GpioView {...p} />,
  },
  { id: "svc", label: "views.svc", icon: "⚙", render: (p) => <ServicesView {...p} /> },
  { id: "ports", label: "views.ports", icon: "⇄", render: (p) => <PortsView {...p} /> },
  {
    id: "cam",
    label: "views.cam",
    icon: "◉",
    when: (b) => isPi(b),
    render: (p) => <CameraView {...p} />,
  },
  { id: "sys", label: "views.sys", icon: "⏻", render: (p) => <SystemView {...p} /> },
  {
    id: "cfg",
    label: "views.cfg",
    icon: "⚒",
    when: (b) => isPi(b),
    render: (p) => <ConfigView {...p} />,
  },
  { id: "apps", label: "views.apps", icon: "▤", render: (p) => <AppsView {...p} /> },
  { id: "ai", label: "views.ai", icon: "✧", render: (p) => <AssistantView {...p} /> },
  { id: "doc", label: "views.doc", icon: "▦", render: (p) => <PassportView {...p} /> },
  { id: "periph", label: "views.periph", icon: "⌬", render: (p) => <PeripheralsView {...p} /> },
  { id: "dev", label: "views.dev", icon: "{}", render: (p) => <DevView {...p} /> },
  { id: "plug", label: "views.plug", icon: "✦", render: (p) => <PluginsView {...p} /> },
  { id: "cron", label: "views.cron", icon: "◷", render: (p) => <SchedulerView {...p} /> },
  { id: "mcu", label: "views.mcu", icon: "⌁", render: (p) => <McuView {...p} /> },
  {
    id: "hw",
    label: "views.hw",
    icon: "✦",
    when: (b) => b.capabilities.gpio !== null && b.capabilities.ssh,
    render: (p) => <SensorsView {...p} />,
  },
  { id: "sync", label: "views.sync", icon: "⇅", render: (p) => <SyncView {...p} /> },
];

export const viewDef = (id: string): ViewDef => VIEWS.find((v) => v.id === id) ?? VIEWS[0];

/** Views that make sense for this board (all SSH views until it has been probed). */
export function viewsFor(session: Session | undefined, virtual = false): ViewDef[] {
  const b = session?.board ?? null;
  const serialOnly = !!b && !b.capabilities.ssh;
  return VIEWS.filter((v) => {
    if (virtual) return v.id === "gpio";
    if (serialOnly) return !!v.serial && (!v.when || v.when(b));
    return !b || !v.when || v.when(b);
  });
}
