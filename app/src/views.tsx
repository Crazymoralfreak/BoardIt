import type { ReactNode } from "react";
import type { Session } from "./session";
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
}

/** Every view a pane can show. Later stages add theirs here. */
export const VIEWS: ViewDef[] = [
  { id: "term", label: "views.term", icon: ">_", render: (p) => <TerminalView {...p} /> },
  { id: "desk", label: "views.desk", icon: "▣", render: (p) => <DesktopView {...p} /> },
  {
    id: "files",
    label: "views.files",
    icon: "▤",
    render: (p) => <FilesView session={p.session} />,
  },
  { id: "tele", label: "views.tele", icon: "♥", render: (p) => <TelemetryView {...p} /> },
  { id: "gpio", label: "views.gpio", icon: "⁞", render: (p) => <GpioView {...p} /> },
  { id: "svc", label: "views.svc", icon: "⚙", render: (p) => <ServicesView {...p} /> },
  { id: "ports", label: "views.ports", icon: "⇄", render: (p) => <PortsView {...p} /> },
  { id: "cam", label: "views.cam", icon: "◉", render: (p) => <CameraView {...p} /> },
  { id: "sys", label: "views.sys", icon: "⏻", render: (p) => <SystemView {...p} /> },
  { id: "cfg", label: "views.cfg", icon: "⚒", render: (p) => <ConfigView {...p} /> },
  { id: "apps", label: "views.apps", icon: "▤", render: (p) => <AppsView {...p} /> },
  { id: "ai", label: "views.ai", icon: "✧", render: (p) => <AssistantView {...p} /> },
  { id: "doc", label: "views.doc", icon: "▦", render: (p) => <PassportView {...p} /> },
  { id: "periph", label: "views.periph", icon: "⌬", render: (p) => <PeripheralsView {...p} /> },
  { id: "dev", label: "views.dev", icon: "{}", render: (p) => <DevView {...p} /> },
  { id: "plug", label: "views.plug", icon: "✦", render: (p) => <PluginsView {...p} /> },
  { id: "cron", label: "views.cron", icon: "◷", render: (p) => <SchedulerView {...p} /> },
  { id: "mcu", label: "views.mcu", icon: "⌁", render: (p) => <McuView {...p} /> },
  { id: "hw", label: "views.hw", icon: "✦", render: (p) => <SensorsView {...p} /> },
  { id: "sync", label: "views.sync", icon: "⇅", render: (p) => <SyncView {...p} /> },
];

export const viewDef = (id: string): ViewDef => VIEWS.find((v) => v.id === id) ?? VIEWS[0];
