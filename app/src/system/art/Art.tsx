/**
 * How parts look on the layout view: Wokwi's drawings where it has the part, ours (in the same
 * flat style) for the boards and modules it has not. Ours are drawn in millimetres at real size;
 * no makers' logos, only the names printed on the boards.
 */
import { createContext, useContext, type JSX } from "react";
import type { PartDef, SysNode } from "../api";
import { BB, MM, type Art as ArtGeom, type ArtPin } from "./geom";
import { useWokwi } from "./wokwi";

type State = Record<string, unknown> | undefined;

const GOLD = "#d9b45a";
const GOLD_D = "#a8873a";
const SILVER = "#cfd4da";
const SILVER_D = "#8d949d";
const HOLE = "#101215";
const WHITE = "#f4f6f8";

const mm = (v: number) => v / MM;

/** One pin of a male header seen from above: black housing, square gold pin. */
function HeaderPin({ x, y }: { x: number; y: number }) {
  const h = 2.54 / 2;
  return (
    <g>
      <rect
        x={x - h}
        y={y - h}
        width={2.54}
        height={2.54}
        fill="#1d1d1f"
        stroke="#0c0c0d"
        strokeWidth={0.12}
      />
      <rect
        x={x - 0.36}
        y={y - 0.36}
        width={0.72}
        height={0.72}
        fill={GOLD}
        stroke={GOLD_D}
        strokeWidth={0.08}
      />
    </g>
  );
}

/** A through-hole pad, as on a breakout board. */
function Pad({ x, y }: { x: number; y: number }) {
  return (
    <g>
      <circle cx={x} cy={y} r={0.85} fill={GOLD} stroke={GOLD_D} strokeWidth={0.1} />
      <circle cx={x} cy={y} r={0.45} fill={HOLE} />
    </g>
  );
}

function Mount({ x, y, r = 1.4 }: { x: number; y: number; r?: number }) {
  return (
    <g>
      <circle cx={x} cy={y} r={r + 0.7} fill={GOLD} opacity={0.85} />
      <circle cx={x} cy={y} r={r} fill={HOLE} />
    </g>
  );
}

function Screw({ x, y }: { x: number; y: number }) {
  return (
    <g>
      <circle cx={x} cy={y} r={1.75} fill={SILVER} stroke={SILVER_D} strokeWidth={0.2} />
      <line
        x1={x - 1.1}
        y1={y + 0.6}
        x2={x + 1.1}
        y2={y - 0.6}
        stroke="#6b727b"
        strokeWidth={0.35}
      />
    </g>
  );
}

/** How far the node is turned: lettering stays readable when it is upside down. */
export const Turn = createContext(0);

function Text({
  x,
  y,
  size,
  children,
  anchor = "start",
  fill = WHITE,
  weight,
}: {
  x: number;
  y: number;
  size: number;
  children: React.ReactNode;
  anchor?: "start" | "middle" | "end";
  fill?: string;
  weight?: number;
}) {
  const turn = useContext(Turn);
  // Turned upside down and back about its anchor, the line would run the other way from it.
  const flip = turn === 180;
  const side = flip && anchor !== "middle" ? (anchor === "start" ? "end" : "start") : anchor;
  return (
    <text
      x={x}
      y={y}
      transform={flip ? `rotate(180 ${x} ${y - size * 0.35})` : undefined}
      fontSize={size}
      fill={fill}
      textAnchor={side}
      fontFamily="ui-sans-serif, system-ui, sans-serif"
      fontWeight={weight}
      className="sys-silk"
    >
      {children}
    </text>
  );
}

/** PCB antenna of an Espressif module: a gold meander. */
function Antenna({ x, y, w, h }: { x: number; y: number; w: number; h: number }) {
  const n = Math.max(3, Math.floor(w / 2));
  const step = w / n;
  let d = `M${x},${y + h}`;
  for (let i = 0; i < n; i++) {
    const up = i % 2 === 0;
    d += ` V${up ? y : y + h} h${step}`;
  }
  return <path d={d} fill="none" stroke={GOLD} strokeWidth={0.45} />;
}

/** Module with an RF shield and a PCB antenna at the top. */
function EspModule({
  x,
  w,
  h,
  ant,
  label,
}: {
  x: number;
  w: number;
  h: number;
  ant: number;
  label: string;
}) {
  return (
    <g>
      <rect x={x} y={0} width={w} height={h} rx={0.4} fill="#23272e" />
      <Antenna x={x + 1.4} y={0.9} w={w - 2.8} h={ant - 1.8} />
      <rect
        x={x + 0.7}
        y={ant + 0.4}
        width={w - 1.4}
        height={h - ant - 1}
        rx={0.5}
        fill={SILVER}
        stroke={SILVER_D}
        strokeWidth={0.2}
      />
      <Text
        x={x + w / 2}
        y={ant + (h - ant) / 2 + 0.6}
        size={1.7}
        anchor="middle"
        fill="#5d646d"
        weight={600}
      >
        {label}
      </Text>
    </g>
  );
}

function Button({ x, y }: { x: number; y: number }) {
  return (
    <g>
      <rect
        x={x - 1.6}
        y={y - 1.4}
        width={3.2}
        height={2.8}
        rx={0.3}
        fill="#d9dce0"
        stroke="#9aa0a7"
        strokeWidth={0.12}
      />
      <circle cx={x} cy={y} r={0.8} fill="#2b2b2b" />
    </g>
  );
}

function Usb({ x, y, w, h, c }: { x: number; y: number; w: number; h: number; c?: boolean }) {
  return (
    <g>
      <rect
        x={x}
        y={y}
        width={w}
        height={h}
        rx={c ? 1.4 : 0.4}
        fill={SILVER}
        stroke={SILVER_D}
        strokeWidth={0.2}
      />
      <rect x={x + 0.8} y={y + h - 1.3} width={w - 1.6} height={0.7} rx={0.3} fill="#4b5158" />
    </g>
  );
}

function Headers({ pins }: { pins: ArtPin[] }) {
  return (
    <>
      {pins.map((p, i) => (
        <HeaderPin key={i} x={mm(p.x)} y={mm(p.y)} />
      ))}
    </>
  );
}

// ---------------------------------------------------------------- Boards

function Pi({ a, model }: { a: ArtGeom; model: "pi5" | "pi4" | "pi3" }) {
  const W = mm(a.w);
  const green = "#1f7a3d";
  const ports =
    model === "pi5"
      ? [
          { x: 37.8, w: 16, eth: true },
          { x: 20.4, w: 13, usb3: true },
          { x: 2.5, w: 13 },
        ]
      : [
          { x: 40.5, w: 13 },
          { x: 22.5, w: 13, usb3: model === "pi4" },
          { x: 2.25, w: 16, eth: true },
        ];
  return (
    <>
      <rect
        x={0}
        y={0}
        width={W}
        height={85}
        rx={3}
        fill={green}
        stroke="#145a2b"
        strokeWidth={0.4}
      />
      {[
        [3.5, 3.5],
        [52.5, 3.5],
        [3.5, 61.5],
        [52.5, 61.5],
      ].map(([x, y], i) => (
        <Mount key={i} x={x} y={y} />
      ))}
      {/* Power and display ports along the left edge */}
      <rect
        x={-1}
        y={model === "pi3" ? 7 : 7.6}
        width={7}
        height={7.2}
        rx={1}
        fill={SILVER}
        stroke={SILVER_D}
        strokeWidth={0.2}
      />
      {model === "pi3" ? (
        <rect
          x={-1}
          y={25}
          width={11}
          height={15}
          rx={0.6}
          fill={SILVER}
          stroke={SILVER_D}
          strokeWidth={0.2}
        />
      ) : (
        <>
          <rect
            x={-0.8}
            y={23}
            width={6.4}
            height={6}
            rx={0.6}
            fill={SILVER}
            stroke={SILVER_D}
            strokeWidth={0.2}
          />
          <rect
            x={-0.8}
            y={36.5}
            width={6.4}
            height={6}
            rx={0.6}
            fill={SILVER}
            stroke={SILVER_D}
            strokeWidth={0.2}
          />
        </>
      )}
      {model !== "pi5" && <rect x={-1.5} y={50.5} width={7.5} height={7} rx={3.2} fill="#1b1b1b" />}
      {/* Processor, memory */}
      <rect
        x={17}
        y={21.5}
        width={14}
        height={14}
        rx={0.8}
        fill={SILVER}
        stroke={SILVER_D}
        strokeWidth={0.25}
      />
      <rect x={17.5} y={38.5} width={13} height={9} rx={0.4} fill="#232323" />
      {model === "pi5" && <rect x={31} y={51} width={7} height={7} rx={0.3} fill="#232323" />}
      {model !== "pi3" && (
        <rect
          x={7}
          y={4.5}
          width={9}
          height={11}
          rx={0.4}
          fill={SILVER}
          stroke={SILVER_D}
          strokeWidth={0.2}
        />
      )}
      <rect
        x={4}
        y={48}
        width={17}
        height={2.2}
        rx={0.3}
        fill="#efe6cf"
        stroke="#cbbf9f"
        strokeWidth={0.12}
      />
      {/* USB and Ethernet at the bottom */}
      {ports.map((p, i) => (
        <g key={i}>
          <rect
            x={p.x}
            y={66}
            width={p.w}
            height={20.5}
            rx={0.6}
            fill={SILVER}
            stroke={SILVER_D}
            strokeWidth={0.25}
          />
          {p.eth ? (
            <>
              <rect x={p.x + 2} y={83.4} width={p.w - 4} height={2.4} fill="#3a3f45" />
              <rect x={p.x + 1} y={67} width={2} height={1.4} fill="#e6b31e" />
              <rect x={p.x + p.w - 3} y={67} width={2} height={1.4} fill="#41c05a" />
            </>
          ) : (
            <rect
              x={p.x + 1.2}
              y={83.6}
              width={p.w - 2.4}
              height={2.1}
              fill={p.usb3 ? "#2b67c9" : "#2f3338"}
            />
          )}
        </g>
      ))}
      <Text x={5} y={62.5} size={3} weight={700}>
        {model === "pi5" ? "Raspberry Pi 5" : model === "pi4" ? "Raspberry Pi 4" : "Raspberry Pi 3"}
      </Text>
      <rect
        x={mm(a.pins[0]?.x ?? 0) - 1.27}
        y={mm(a.pins[0]?.y ?? 0) - 1.27}
        width={2 * 2.54}
        height={20 * 2.54}
        fill="#1d1d1f"
      />
      <Headers pins={a.pins} />
    </>
  );
}

function PiZero({ a }: { a: ArtGeom }) {
  return (
    <>
      <rect
        x={0}
        y={0}
        width={30}
        height={65}
        rx={3}
        fill="#1f7a3d"
        stroke="#145a2b"
        strokeWidth={0.4}
      />
      {[
        [3.5, 3.5],
        [26.5, 3.5],
        [3.5, 61.5],
        [26.5, 61.5],
      ].map(([x, y], i) => (
        <Mount key={i} x={x} y={y} />
      ))}
      <rect
        x={8}
        y={-1.5}
        width={14}
        height={4.5}
        rx={0.4}
        fill={SILVER}
        stroke={SILVER_D}
        strokeWidth={0.2}
      />
      <rect
        x={-0.8}
        y={7.4}
        width={6.8}
        height={10}
        rx={0.6}
        fill={SILVER}
        stroke={SILVER_D}
        strokeWidth={0.2}
      />
      <Usb x={-0.6} y={37.6} w={5.1} h={7.6} />
      <Usb x={-0.6} y={50.2} w={5.1} h={7.6} />
      <rect
        x={6}
        y={25}
        width={14}
        height={14}
        rx={0.6}
        fill={SILVER}
        stroke={SILVER_D}
        strokeWidth={0.25}
      />
      <rect
        x={7}
        y={60}
        width={16}
        height={4.5}
        rx={0.3}
        fill="#efe6cf"
        stroke="#cbbf9f"
        strokeWidth={0.12}
      />
      <Text x={6} y={22} size={2.6} weight={700}>
        Zero 2 W
      </Text>
      <rect
        x={mm(a.pins[0]?.x ?? 0) - 1.27}
        y={mm(a.pins[0]?.y ?? 0) - 1.27}
        width={2 * 2.54}
        height={20 * 2.54}
        fill="#1d1d1f"
      />
      <Headers pins={a.pins} />
    </>
  );
}

function Jetson({ a }: { a: ArtGeom }) {
  const fins = [];
  for (let x = 7; x <= 63; x += 2.6) fins.push(x);
  return (
    <>
      <rect
        x={0}
        y={0}
        width={79}
        height={100}
        rx={3}
        fill="#1d2530"
        stroke="#121820"
        strokeWidth={0.4}
      />
      {[
        [3.5, 3.5],
        [75.5, 3.5],
        [3.5, 96.5],
        [75.5, 96.5],
      ].map(([x, y], i) => (
        <Mount key={i} x={x} y={y} />
      ))}
      <rect
        x={4}
        y={7}
        width={62}
        height={58}
        rx={2}
        fill="#2b2f36"
        stroke="#1a1d22"
        strokeWidth={0.4}
      />
      {fins.map((x) => (
        <line key={x} x1={x} y1={10} x2={x} y2={62} stroke="#3d434c" strokeWidth={1.1} />
      ))}
      <circle cx={35} cy={36} r={18} fill="#16191d" stroke="#454b55" strokeWidth={0.6} />
      {[0, 60, 120, 180, 240, 300].map((r) => (
        <path
          key={r}
          d="M35,36 q6,-4 12,-13"
          stroke="#30353c"
          strokeWidth={2.2}
          fill="none"
          transform={`rotate(${r} 35 36)`}
        />
      ))}
      <circle cx={35} cy={36} r={5.5} fill="#2b2f36" />
      <rect x={-1.5} y={70} width={9.5} height={8} rx={1} fill="#151515" />
      <Usb x={4} y={84} w={13} h={16.5} />
      <Usb x={19} y={84} w={13} h={16.5} />
      <rect
        x={35}
        y={82}
        width={16}
        height={18.5}
        rx={0.6}
        fill={SILVER}
        stroke={SILVER_D}
        strokeWidth={0.25}
      />
      <rect x={55} y={90} width={11} height={10.5} rx={0.6} fill="#151515" />
      <Text x={6} y={75} size={3.4} weight={700} fill="#cfd6df">
        Jetson Orin Nano
      </Text>
      <rect
        x={mm(a.pins[0]?.x ?? 0) - 1.27}
        y={mm(a.pins[0]?.y ?? 0) - 1.27}
        width={2 * 2.54}
        height={20 * 2.54}
        fill="#1d1d1f"
      />
      <Headers pins={a.pins} />
    </>
  );
}

function Esp({ a, chip }: { a: ArtGeom; chip: "esp32" | "esp32s3" | "esp32c3" }) {
  const W = mm(a.w);
  const H = mm(a.h);
  const mod =
    chip === "esp32c3"
      ? { w: 13.2, h: 16.6, ant: 4.6, label: "ESP32-C3" }
      : chip === "esp32s3"
        ? { w: 18, h: 25.5, ant: 6.5, label: "ESP32-S3" }
        : { w: 18, h: 25.5, ant: 6.5, label: "ESP32" };
  return (
    <>
      <rect
        x={0}
        y={0}
        width={W}
        height={H}
        rx={1.2}
        fill="#1c1f24"
        stroke="#0f1114"
        strokeWidth={0.3}
      />
      <EspModule x={(W - mod.w) / 2} w={mod.w} h={mod.h} ant={mod.ant} label={mod.label} />
      <Headers pins={a.pins} />
      {chip === "esp32s3" ? (
        <>
          <Usb x={4.2} y={H - 4.2} w={7.4} h={4.6} c />
          <Usb x={13.8} y={H - 4.2} w={7.4} h={4.6} c />
        </>
      ) : (
        <Usb x={W / 2 - 3.6} y={H - 4.4} w={7.2} h={5} />
      )}
      <Button x={5.2} y={H - 7} />
      <Button x={W - 5.2} y={H - 7} />
      <rect x={W / 2 - 3} y={mod.h + 8} width={6} height={6} rx={0.3} fill="#121212" />
      <circle cx={W / 2 + 6} cy={mod.h + 4} r={0.55} fill="#ff4d4d" />
      {chip !== "esp32" && (
        <circle
          cx={W / 2 - 6}
          cy={mod.h + 4}
          r={0.9}
          fill="#f2f2f2"
          stroke="#bbb"
          strokeWidth={0.1}
        />
      )}
      <Text x={W / 2} y={H - 11.5} size={1.9} anchor="middle" fill="#cfd6df" weight={600}>
        {chip === "esp32c3" ? "DevKitM-1" : chip === "esp32s3" ? "DevKitC-1" : "DevKitC"}
      </Text>
    </>
  );
}

function Pico({ a }: { a: ArtGeom }) {
  return (
    <>
      <rect
        x={0}
        y={0}
        width={21}
        height={51}
        rx={1}
        fill="#1f6f3c"
        stroke="#145a2b"
        strokeWidth={0.3}
      />
      {a.pins.map((p, i) => {
        const x = mm(p.x);
        const y = mm(p.y);
        const left = p.dir === "l";
        return (
          <g key={i}>
            <rect x={left ? 0 : x} y={y - 0.8} width={left ? x : 21 - x} height={1.6} fill={GOLD} />
            <circle cx={x} cy={y} r={0.85} fill={GOLD} stroke={GOLD_D} strokeWidth={0.1} />
            <circle cx={x} cy={y} r={0.45} fill={HOLE} />
          </g>
        );
      })}
      <Usb x={6.5} y={-1.3} w={8} h={5.6} />
      <rect
        x={2.7}
        y={9.5}
        width={4}
        height={4.2}
        rx={0.3}
        fill="#e9e9e9"
        stroke="#bdbdbd"
        strokeWidth={0.12}
      />
      <circle cx={4.7} cy={11.6} r={1.2} fill="#fafafa" stroke="#bbb" strokeWidth={0.12} />
      <rect x={14.5} y={5.5} width={1.4} height={0.9} fill="#6fdc5a" />
      <rect x={8.5} y={15} width={4} height={4} rx={0.2} fill="#222" />
      <rect x={7} y={24.5} width={7} height={7} rx={0.3} fill="#141414" />
      {[8.5, 10.5, 12.5].map((x) => (
        <circle key={x} cx={x} cy={49.3} r={0.55} fill={GOLD} />
      ))}
      <Text x={10.5} y={42} size={2.6} anchor="middle" weight={700}>
        Pico
      </Text>
    </>
  );
}

// ---------------------------------------------------------------- Modules

function Relay({ a, on }: { a: ArtGeom; on: boolean }) {
  const pin = (id: string) => a.pins.find((p) => (p.id ?? p.label) === id)!;
  return (
    <>
      <rect
        x={0}
        y={0}
        width={50}
        height={26}
        rx={1.2}
        fill="#1e5ab8"
        stroke="#163f82"
        strokeWidth={0.3}
      />
      {["VCC", "GND", "IN"].map((id) => (
        <g key={id}>
          <HeaderPin x={mm(pin(id).x)} y={mm(pin(id).y)} />
          <Text x={3.8} y={mm(pin(id).y) + 0.6} size={1.6}>
            {id}
          </Text>
        </g>
      ))}
      <rect
        x={13}
        y={3}
        width={21}
        height={17}
        rx={0.6}
        fill="#2d6fe0"
        stroke="#1b4fa8"
        strokeWidth={0.3}
      />
      <Text x={23.5} y={11} size={2.4} anchor="middle" weight={700}>
        5VDC
      </Text>
      <Text x={23.5} y={14.6} size={1.3} anchor="middle">
        10A 250VAC
      </Text>
      <rect
        x={42.6}
        y={3}
        width={7.4}
        height={20}
        rx={0.5}
        fill="#2f8f4e"
        stroke="#1f6a38"
        strokeWidth={0.2}
      />
      {["NO", "COM", "NC"].map((id) => (
        <g key={id}>
          <Screw x={mm(pin(id).x)} y={mm(pin(id).y)} />
          <Text x={41.8} y={mm(pin(id).y) + 0.6} size={1.5} anchor="end">
            {id}
          </Text>
        </g>
      ))}
      <rect x={7} y={3.5} width={2.6} height={2} rx={0.2} fill="#151515" />
      {on && <circle cx={7.5} cy={22.5} r={2.2} fill="#ff3b3b" opacity={0.35} />}
      <circle cx={7.5} cy={22.5} r={0.8} fill={on ? "#ff3b3b" : "#5a1d1d"} />
    </>
  );
}

function Soil({ a }: { a: ArtGeom }) {
  return (
    <>
      <rect
        x={0}
        y={0}
        width={24}
        height={20}
        rx={1}
        fill="#b8322f"
        stroke="#86211f"
        strokeWidth={0.3}
      />
      {a.pins.map((p) => (
        <g key={p.label}>
          <HeaderPin x={mm(p.x)} y={mm(p.y)} />
          <Text x={3.8} y={mm(p.y) + 0.6} size={1.6}>
            {p.label}
          </Text>
        </g>
      ))}
      <rect x={10.5} y={2} width={6} height={6} rx={0.5} fill="#2f5fd0" />
      <circle cx={13.5} cy={5} r={1.6} fill={GOLD} />
      <path d="M12.4,5 h2.2 M13.5,3.9 v2.2" stroke={GOLD_D} strokeWidth={0.35} />
      <rect x={11} y={11.5} width={5.5} height={6} rx={0.2} fill="#151515" />
      <circle cx={20.5} cy={4} r={0.6} fill="#ff4d4d" />
      <circle cx={20.5} cy={7} r={0.6} fill="#3ddc84" />
      <path d="M24,8 h3 M24,12 h3" stroke="#9aa0a7" strokeWidth={0.6} />
      <rect
        x={27}
        y={1}
        width={6}
        height={18}
        rx={0.6}
        fill="#c9c9c0"
        stroke="#9e9e94"
        strokeWidth={0.2}
      />
      <rect
        x={32}
        y={2}
        width={29.5}
        height={5.5}
        rx={2.7}
        fill={GOLD}
        stroke={GOLD_D}
        strokeWidth={0.2}
      />
      <rect
        x={32}
        y={12.5}
        width={29.5}
        height={5.5}
        rx={2.7}
        fill={GOLD}
        stroke={GOLD_D}
        strokeWidth={0.2}
      />
    </>
  );
}

function Breakout({
  a,
  pcb,
  w,
  h,
  labelY,
  children,
}: {
  a: ArtGeom;
  pcb: string;
  w: number;
  h: number;
  labelY: number;
  children?: React.ReactNode;
}) {
  return (
    <>
      <rect
        x={0}
        y={0}
        width={w}
        height={h}
        rx={1}
        fill={pcb}
        stroke="#00000055"
        strokeWidth={0.25}
      />
      {children}
      {a.pins.map((p) => (
        <g key={p.label}>
          <Pad x={mm(p.x)} y={mm(p.y)} />
          <Text x={mm(p.x)} y={labelY} size={1.1} anchor="middle">
            {p.label}
          </Text>
        </g>
      ))}
    </>
  );
}

function Oled({ a, text }: { a: ArtGeom; text: string }) {
  const lines = text.split("\n").slice(0, 4);
  return (
    <Breakout a={a} pcb="#1a3d6e" w={27} h={27.5} labelY={4.3}>
      <rect x={0.4} y={5.4} width={26.2} height={18.4} rx={0.4} fill="#0a0d12" />
      <rect x={1.8} y={7.2} width={23.4} height={12.4} fill="#05070a" />
      <rect x={9} y={23.8} width={9} height={2.6} fill="#c79b3b" opacity={0.9} />
      {lines.map((l, i) => (
        <text
          key={i}
          x={2.4}
          y={10 + i * 2.7}
          fontSize={2.1}
          fill="#7fdcff"
          fontFamily="ui-monospace, monospace"
        >
          {l}
        </text>
      ))}
    </Breakout>
  );
}

function Ds18b20({ a }: { a: ArtGeom }) {
  return (
    <>
      {a.pins.map((p) => (
        <line
          key={p.label}
          x1={mm(p.x)}
          y1={6.4}
          x2={mm(p.x)}
          y2={mm(p.y)}
          stroke={SILVER}
          strokeWidth={0.45}
        />
      ))}
      <path d="M0.9,6.6 L0.9,3.2 A2.6,2.6 0 0 1 6.1,3.2 L6.1,6.6 Z" fill="#1d1d1d" />
      <Text x={3.5} y={5.4} size={0.9} anchor="middle" fill="#8c8c8c">
        18B20
      </Text>
    </>
  );
}

function Pump({ on }: { on: boolean }) {
  return (
    <>
      <path d="M1,9 H11" stroke="#d33a3a" strokeWidth={0.9} strokeLinecap="round" />
      <path d="M1,13 H11" stroke="#222" strokeWidth={0.9} strokeLinecap="round" />
      <rect
        x={11}
        y={4}
        width={24.5}
        height={14}
        rx={6}
        fill="#2c2f33"
        stroke="#1b1d20"
        strokeWidth={0.3}
      />
      <rect x={13} y={5.5} width={20} height={2} rx={1} fill="#fff" opacity={0.12} />
      {[28, 29.6, 31.2].map((x) => (
        <line key={x} x1={x} y1={8} x2={x} y2={14} stroke="#16181b" strokeWidth={0.6} />
      ))}
      <rect
        x={35}
        y={8.5}
        width={8}
        height={5}
        rx={1}
        fill="#e7e7e7"
        stroke="#b5b5b5"
        strokeWidth={0.2}
      />
      {on &&
        [
          [44.5, 9.5],
          [46.5, 11.5],
          [44.8, 13.4],
        ].map(([x, y], i) => <circle key={i} cx={x} cy={y} r={0.7} fill="#4fb3ff" />)}
    </>
  );
}

function Supply({ a, battery, volts = 5 }: { a: ArtGeom; battery: boolean; volts?: number }) {
  const [p1, p2] = a.pins;
  const tx = mm(p1.x) - 4;
  return (
    <>
      <rect
        x={tx}
        y={0}
        width={mm(p2.x) - mm(p1.x) + 8}
        height={7}
        rx={0.6}
        fill="#2f8f4e"
        stroke="#1f6a38"
        strokeWidth={0.2}
      />
      <Screw x={mm(p1.x)} y={mm(p1.y)} />
      <Screw x={mm(p2.x)} y={mm(p2.y)} />
      {battery ? (
        <>
          <rect
            x={0.5}
            y={6}
            width={43}
            height={18.5}
            rx={3}
            fill="#3a3f47"
            stroke="#262a30"
            strokeWidth={0.3}
          />
          {[31, 33.2, 35.4, 37.6].map((x) => (
            <circle key={x} cx={x} cy={10} r={0.6} fill="#4fb3ff" />
          ))}
          <rect x={1.5} y={12} width={2.5} height={6} fill={SILVER} />
          <Text x={22} y={19.5} size={2.4} anchor="middle" fill="#d8dde4" weight={600}>
            Li-ion 5V
          </Text>
        </>
      ) : (
        <>
          <rect
            x={1}
            y={6.5}
            width={34}
            height={19.5}
            rx={2.2}
            fill="#26292e"
            stroke="#15171a"
            strokeWidth={0.3}
          />
          <rect x={-2} y={14} width={3} height={3} fill="#1b1b1b" />
          <circle cx={30} cy={10} r={0.7} fill="#3ddc84" />
          <Text x={18} y={20} size={3} anchor="middle" weight={700}>
            {volts === 12 ? "12V ⎓ 5A" : "5V ⎓ 3A"}
          </Text>
        </>
      )}
      <Text x={mm(p1.x)} y={9.8} size={1.6} anchor="middle">
        {volts === 12 ? "+12V" : "+5V"}
      </Text>
      <Text x={mm(p2.x)} y={9.8} size={1.6} anchor="middle">
        GND
      </Text>
    </>
  );
}

// ---------------------------------------------------------------- More modules (0.1.3)

/** Header pins with their names printed beside them, on the board. */
function Pins({
  a,
  screw,
  size = 1.3,
}: {
  a: ArtGeom;
  /** Pin ids drawn as screw terminals instead of header pins. */
  screw?: string[];
  size?: number;
}) {
  return (
    <>
      {a.pins.map((p) => {
        const x = mm(p.x);
        const y = mm(p.y);
        const isScrew = screw?.includes(p.id ?? p.label);
        const pin = isScrew ? <Screw x={x} y={y} /> : <HeaderPin x={x} y={y} />;
        const gap = isScrew ? 2.4 : 1.9;
        let label: JSX.Element;
        if (p.dir === "l" || p.dir === "r") {
          label = (
            <Text
              x={p.dir === "l" ? x + gap : x - gap}
              y={y + size * 0.36}
              size={size}
              anchor={p.dir === "l" ? "start" : "end"}
            >
              {p.label}
            </Text>
          );
        } else {
          const ty = p.dir === "d" ? y - gap : y + gap;
          label = (
            <text
              x={x}
              y={ty}
              fontSize={size * 0.8}
              fill={WHITE}
              textAnchor={p.dir === "d" ? "start" : "end"}
              transform={`rotate(-90 ${x} ${ty})`}
              dominantBaseline="middle"
              fontFamily="ui-sans-serif, system-ui, sans-serif"
              className="sys-silk"
            >
              {p.label}
            </text>
          );
        }
        return (
          <g key={p.id ?? p.label}>
            {pin}
            {label}
          </g>
        );
      })}
    </>
  );
}

function Pcb({ w, h, fill, rx = 1 }: { w: number; h: number; fill: string; rx?: number }) {
  return (
    <rect
      x={0}
      y={0}
      width={w}
      height={h}
      rx={rx}
      fill={fill}
      stroke="#00000055"
      strokeWidth={0.25}
    />
  );
}

/** A two-wire lead from the pins to a part: red to +, black to −. */
function Leads({ a, to }: { a: ArtGeom; to: number }) {
  return (
    <>
      {a.pins.map((p, i) => (
        <path
          key={p.label}
          d={`M${mm(p.x)},${mm(p.y)} H${to}`}
          stroke={i === 0 ? "#d33a3a" : "#222"}
          strokeWidth={0.9}
          strokeLinecap="round"
        />
      ))}
    </>
  );
}

function Resistor({ x, y, w = 6 }: { x: number; y: number; w?: number }) {
  return (
    <g>
      <line x1={x - 1} y1={y} x2={x + w + 1} y2={y} stroke={SILVER} strokeWidth={0.4} />
      <rect x={x} y={y - 0.9} width={w} height={1.8} rx={0.8} fill="#d8c39a" />
      {[1.2, 2.2, 3.2, 4.8].map((d, i) => (
        <rect
          key={d}
          x={x + d}
          y={y - 0.9}
          width={0.45}
          height={1.8}
          fill={["#8b4513", "#111", "#e3342f", "#c9a227"][i]}
        />
      ))}
    </g>
  );
}

function Divider({ a }: { a: ArtGeom }) {
  return (
    <>
      <Pcb w={16} h={9} fill="#2b5d34" />
      <Resistor x={3.4} y={2.6} />
      <Resistor x={3.4} y={6.4} />
      <Text x={8} y={5.2} size={0.9} anchor="middle" fill="#cfe8d2">
        10k / 20k
      </Text>
      <Pins a={a} size={1.0} />
    </>
  );
}

function Reed({ a, on }: { a: ArtGeom; on: boolean }) {
  return (
    <>
      <line x1={1} y1={4} x2={33} y2={4} stroke={SILVER} strokeWidth={0.45} />
      <rect
        x={8}
        y={2}
        width={18}
        height={4}
        rx={2}
        fill="#cfe9f5"
        opacity={0.55}
        stroke="#9cc4d6"
        strokeWidth={0.2}
      />
      <path
        d={on ? "M9,4 H17 M17,4 H25" : "M9,4 H16.4 M17.6,3.4 L25,4"}
        stroke={GOLD_D}
        strokeWidth={0.5}
      />
      <Pins a={a} size={1.0} />
    </>
  );
}

function Float({ a, on }: { a: ArtGeom; on: boolean }) {
  const y = on ? 12 : 19;
  return (
    <>
      {a.pins.map((p) => (
        <line
          key={p.label}
          x1={mm(p.x)}
          y1={mm(p.y)}
          x2={mm(p.x)}
          y2={6}
          stroke={SILVER}
          strokeWidth={0.4}
        />
      ))}
      <rect x={6.5} y={5} width={3} height={27} rx={1.2} fill="#e9e9e4" stroke="#b7b7ae" />
      <rect x={3} y={y} width={10} height={8} rx={3.5} fill="#f2f2ee" stroke="#b7b7ae" />
      <rect x={1} y={4} width={14} height={2.4} rx={0.8} fill="#2c2f33" />
    </>
  );
}

function Ttp223({ a, on }: { a: ArtGeom; on: boolean }) {
  return (
    <>
      <Pcb w={15} h={11} fill="#c0392b" />
      <circle cx={10} cy={5.5} r={3.6} fill="none" stroke={GOLD} strokeWidth={0.6} />
      <circle cx={10} cy={5.5} r={2.2} fill={GOLD} opacity={0.6} />
      <circle cx={13.4} cy={1.6} r={0.5} fill={on ? "#ff4d4d" : "#5a1d1d"} />
      <Pins a={a} size={0.9} />
    </>
  );
}

function BuzzerModule({ a, on }: { a: ArtGeom; on: boolean }) {
  return (
    <>
      <Pcb w={20} h={15} fill="#1e5ab8" />
      <circle cx={13} cy={7.5} r={5.6} fill="#151515" />
      <circle cx={13} cy={7.5} r={1.1} fill="#2c2c2c" />
      <Text x={13} y={13.9} size={0.9} anchor="middle">
        +
      </Text>
      {on && (
        <Text x={19.5} y={2.6} size={2} anchor="end" fill="#ffd166">
          ♪
        </Text>
      )}
      <Pins a={a} size={1.0} />
    </>
  );
}

function Strip({ a, color }: { a: ArtGeom; color?: string }) {
  const lit = color && color !== "#000000" ? color : undefined;
  return (
    <>
      <rect x={0} y={0} width={136} height={10} rx={0.6} fill="#f2f2f2" stroke="#c8c8c8" />
      <rect x={0} y={0.8} width={4.6} height={8.4} fill="#c79b3b" opacity={0.8} />
      {Array.from({ length: 8 }, (_, i) => {
        const x = 10 + i * 16.6;
        return (
          <g key={i}>
            {lit && <circle cx={x + 2.5} cy={5} r={5} fill={lit} opacity={0.35} />}
            <rect
              x={x}
              y={2.5}
              width={5}
              height={5}
              fill="#fafafa"
              stroke="#bdbdbd"
              strokeWidth={0.2}
            />
            <circle cx={x + 2.5} cy={5} r={1.6} fill={lit ?? "#e5e5e5"} />
            <Text x={x + 9} y={8.8} size={0.8} anchor="middle" fill="#8a8a8a">
              ✂
            </Text>
          </g>
        );
      })}
      {a.pins.map((p) => (
        <g key={p.label}>
          <circle cx={mm(p.x)} cy={mm(p.y)} r={0.8} fill={GOLD} />
          <Text x={2.4} y={mm(p.y) + 0.35} size={0.9} fill="#444">
            {p.label}
          </Text>
        </g>
      ))}
    </>
  );
}

function Tm1637({ a, text }: { a: ArtGeom; text: string }) {
  const digits = (text.replace(/[^0-9 .:-]/g, "") || "    ").slice(-4).padStart(4, " ");
  return (
    <>
      <Pcb w={42} h={24} fill="#1e5ab8" />
      <rect x={8} y={3} width={31} height={18} rx={0.8} fill="#111" />
      {digits.split("").map((d, i) => (
        <text
          key={i}
          x={12 + i * 7.4}
          y={17}
          fontSize={11}
          fill={d.trim() ? "#ff3b3b" : "#3a1414"}
          fontFamily="ui-monospace, monospace"
        >
          {d.trim() ? d : "8"}
        </text>
      ))}
      <Pins a={a} size={1.0} />
    </>
  );
}

function Ina219({ a }: { a: ArtGeom }) {
  return (
    <>
      <Pcb w={25.5} h={22.5} fill="#6b3fa0" />
      <rect x={20} y={5.5} width={5.5} height={11.5} rx={0.5} fill="#2f8f4e" />
      <rect x={10} y={9} width={5} height={2.6} fill="#1a1a1a" />
      <Text x={12.5} y={7.6} size={1} anchor="middle">
        R100
      </Text>
      <rect x={9.5} y={14} width={4} height={4} fill="#1a1a1a" />
      <Text x={12} y={21} size={1.3} anchor="middle" weight={600}>
        INA219
      </Text>
      <Pins a={a} screw={["VIN+", "VIN-"]} size={1.0} />
    </>
  );
}

function Ads1115({ a }: { a: ArtGeom }) {
  return (
    <>
      <Pcb w={28} h={18} fill="#1a3d6e" />
      <rect x={11} y={6} width={6} height={6} fill="#1a1a1a" />
      <Text x={14} y={15.8} size={1.2} anchor="middle" weight={600}>
        ADS1115
      </Text>
      <Pins a={a} size={1.0} />
    </>
  );
}

function Rc522({ a, card }: { a: ArtGeom; card?: string }) {
  return (
    <>
      <Pcb w={40} h={60} fill="#1e5ab8" />
      <rect x={4} y={4} width={32} height={32} rx={2} fill="none" stroke={GOLD} strokeWidth={0.8} />
      <rect
        x={7}
        y={7}
        width={26}
        height={26}
        rx={1.5}
        fill="none"
        stroke={GOLD}
        strokeWidth={0.6}
      />
      <rect x={15} y={40} width={10} height={7} fill="#1a1a1a" />
      <Mount x={3.5} y={52} r={1.3} />
      <Mount x={36.5} y={52} r={1.3} />
      <Text x={20} y={20.5} size={2} anchor="middle" fill="#cfe1ff">
        RFID-RC522
      </Text>
      {card && (
        <Text x={20} y={26} size={1.6} anchor="middle" fill="#ffd166">
          {card}
        </Text>
      )}
      <Pins a={a} size={1.0} />
    </>
  );
}

function L298n({ a }: { a: ArtGeom }) {
  return (
    <>
      <Pcb w={43} h={43} fill="#c0392b" />
      <rect x={11} y={2} width={21} height={20} rx={0.6} fill="#2a2d31" />
      {[13, 15.5, 18, 20.5, 23, 25.5, 28].map((x) => (
        <rect key={x} x={x} y={3} width={1.3} height={18} fill="#3d4146" />
      ))}
      <rect x={0} y={9} width={6} height={11} rx={0.5} fill="#2f80d0" />
      <rect x={37} y={9} width={6} height={11} rx={0.5} fill="#2f80d0" />
      <rect x={3} y={38} width={16} height={6} rx={0.5} fill="#2f80d0" />
      <circle cx={8} cy={30} r={3} fill="#2c2c2c" />
      <circle cx={35} cy={30} r={3} fill="#2c2c2c" />
      <Text x={21.5} y={26.5} size={1.6} anchor="middle" weight={700}>
        L298N
      </Text>
      <Pins a={a} screw={["OUT1", "OUT2", "OUT3", "OUT4", "VS", "GND", "V5"]} size={0.9} />
    </>
  );
}

function DcMotor({ a, dir, speed }: { a: ArtGeom; dir: number; speed: number }) {
  return (
    <>
      <Leads a={a} to={9} />
      <rect x={9} y={3} width={22} height={17} rx={2} fill="#c9ccd1" stroke="#8d949d" />
      <rect x={30} y={1} width={35} height={21} rx={1.5} fill="#f4c430" stroke="#c9a227" />
      <circle cx={56} cy={11.5} r={3.5} fill="#f0d27a" stroke="#c9a227" />
      <rect
        x={54.8}
        y={7}
        width={2.4}
        height={9}
        fill="#fff6d0"
        stroke="#c9a227"
        strokeWidth={0.2}
      />
      {dir !== 0 && (
        <Text x={44} y={13} size={3.4} anchor="middle" fill="#7a5c00" weight={700}>
          {dir > 0 ? "↻" : "↺"} {Math.round(speed)}%
        </Text>
      )}
    </>
  );
}

function Stepper({ a, angle }: { a: ArtGeom; angle: number }) {
  return (
    <>
      <Pcb w={34} h={34} fill="#2b5d34" />
      <rect x={12} y={5} width={8} height={14} rx={0.5} fill="#1a1a1a" />
      <Text x={16} y={23} size={1.2} anchor="middle">
        ULN2003
      </Text>
      {[0, 1, 2, 3].map((i) => (
        <circle key={i} cx={27} cy={7 + i * 4} r={0.9} fill="#ff4d4d" opacity={0.7} />
      ))}
      <path d="M34,17 H40" stroke="#3a6fd8" strokeWidth={2} />
      <circle cx={55} cy={17} r={14} fill="#c9ccd1" stroke="#8d949d" strokeWidth={0.4} />
      <circle cx={55} cy={17} r={9} fill="#b0b5bc" />
      <g transform={`rotate(${angle} 55 17)`}>
        <rect
          x={54}
          y={8}
          width={2}
          height={9}
          rx={0.6}
          fill="#f4c430"
          stroke="#a8873a"
          strokeWidth={0.2}
        />
      </g>
      <circle cx={55} cy={17} r={2} fill="#f4c430" />
      <Pins a={a} size={1.0} />
    </>
  );
}

function Fan({ a, on }: { a: ArtGeom; on: boolean }) {
  return (
    <>
      <Leads a={a} to={6} />
      <rect x={6} y={0} width={40} height={40} rx={3} fill="#2a2d31" stroke="#16181b" />
      <circle cx={26} cy={20} r={17} fill="#16181b" />
      <g className={on ? "sys-spin" : undefined} style={{ transformOrigin: "26px 20px" }}>
        {[0, 72, 144, 216, 288].map((r) => (
          <path
            key={r}
            d="M26,20 C30,8 37,10 36,16 C34,19 29,20 26,20 Z"
            fill="#3d4146"
            transform={`rotate(${r} 26 20)`}
          />
        ))}
      </g>
      <circle cx={26} cy={20} r={5} fill="#2a2d31" />
      {[8.5, 43.5].flatMap((x) =>
        [2.5, 37.5].map((y) => <circle key={`${x}${y}`} cx={x} cy={y} r={1.4} fill="#0c0c0d" />),
      )}
    </>
  );
}

function Lock({ a, on }: { a: ArtGeom; on: boolean }) {
  return (
    <>
      <Leads a={a} to={8} />
      <rect x={8} y={2} width={40} height={24} rx={1.5} fill="#c9ccd1" stroke="#8d949d" />
      <rect x={12} y={6} width={22} height={16} rx={1} fill="#3a3f47" />
      <rect
        x={on ? 46 : 48}
        y={10}
        width={12}
        height={8}
        rx={1.5}
        fill="#e6e8eb"
        stroke="#8d949d"
      />
      <Text x={23} y={15.5} size={2.4} anchor="middle" weight={700}>
        12V
      </Text>
      <Text x={23} y={24.5} size={1.6} anchor="middle" fill="#3a3f47">
        {on ? "OPEN" : "LOCK"}
      </Text>
    </>
  );
}

function Heater({ a, on }: { a: ArtGeom; on: boolean }) {
  return (
    <>
      <Leads a={a} to={8} />
      <rect
        x={8}
        y={0}
        width={48}
        height={36}
        rx={3}
        fill={on ? "#d9622b" : "#8a3d1f"}
        stroke="#5c2814"
      />
      <path
        d="M12,6 H52 V12 H12 V18 H52 V24 H12 V30 H52"
        fill="none"
        stroke={on ? "#ffd2a6" : "#b86a45"}
        strokeWidth={0.8}
      />
      <Text x={32} y={21} size={3} anchor="middle" weight={700}>
        12V 10W
      </Text>
    </>
  );
}

function GrowLight({ a, on }: { a: ArtGeom; on: boolean }) {
  return (
    <>
      <rect x={0} y={0} width={104} height={10} rx={0.6} fill="#f2f2f2" stroke="#c8c8c8" />
      {Array.from({ length: 16 }, (_, i) => {
        const x = 8 + i * 6;
        const c = i % 4 === 3 ? "#3b6cff" : "#ff2a4d";
        return (
          <g key={i}>
            {on && <circle cx={x + 2} cy={5} r={3.4} fill={c} opacity={0.3} />}
            <rect
              x={x}
              y={3}
              width={4}
              height={4}
              fill={on ? c : "#e0e0e0"}
              stroke="#bdbdbd"
              strokeWidth={0.15}
            />
          </g>
        );
      })}
      {a.pins.map((p) => (
        <g key={p.label}>
          <circle cx={mm(p.x)} cy={mm(p.y)} r={0.8} fill={GOLD} />
        </g>
      ))}
    </>
  );
}

/** A half-size breadboard: holes, the middle channel, and the + / − rails. */
function Breadboard({ a }: { a: ArtGeom }) {
  const W = BB.w;
  const H = BB.h;
  return (
    <>
      <rect
        x={0}
        y={0}
        width={W}
        height={H}
        rx={1.4}
        fill="#f4f1e8"
        stroke="#d6d0bf"
        strokeWidth={0.3}
      />
      <rect x={1} y={25.4} width={W - 2} height={1.6} rx={0.6} fill="#e2ddcd" />
      {[
        [2.2, "#d33a3a"],
        [7.3, "#3a6fd8"],
        [48.2, "#3a6fd8"],
        [53.3, "#d33a3a"],
      ].map(([y, c]) => (
        <line
          key={String(y)}
          x1={2}
          y1={y as number}
          x2={W - 2}
          y2={y as number}
          stroke={c as string}
          strokeWidth={0.3}
        />
      ))}
      {a.pins.map((p) => (
        <rect
          key={p.id}
          x={mm(p.x) - 0.5}
          y={mm(p.y) - 0.5}
          width={1}
          height={1}
          rx={0.15}
          fill="#3b3a36"
        />
      ))}
      {[1, 5, 10, 15, 20, 25, 30].map((c) => (
        <g key={c}>
          <Text x={BB.col(c)} y={10.2} size={1.1} anchor="middle" fill="#8a8473">
            {c}
          </Text>
          <Text x={BB.col(c)} y={41.9} size={1.1} anchor="middle" fill="#8a8473">
            {c}
          </Text>
        </g>
      ))}
      {"abcdefghij".split("").map((r, i) => (
        <Text key={r} x={1.6} y={BB.row(i) + 0.4} size={1.1} anchor="middle" fill="#8a8473">
          {r}
        </Text>
      ))}
    </>
  );
}

// ---------------------------------------------------------------- Not drawn in mm

function Service({
  def,
  node,
  a,
  russian,
}: {
  def: PartDef;
  node: SysNode;
  a: ArtGeom;
  russian: boolean;
}) {
  const color =
    def.id === "mqtt-broker" ? "#7c5cff" : def.id === "home-assistant" ? "#1aa6d9" : "#2f9be0";
  const host = (node.props?.host ?? def.props?.host) as string | undefined;
  const icon: Record<string, JSX.Element> = {
    "mqtt-broker": (
      <g stroke="#fff" strokeWidth={2.2} fill="none" strokeLinecap="round">
        <circle cx={32} cy={32} r={3} fill="#fff" />
        <path d="M25,25 a10,10 0 0 0 0,14 M39,25 a10,10 0 0 1 0,14 M21,21 a16,16 0 0 0 0,22 M43,21 a16,16 0 0 1 0,22" />
      </g>
    ),
    "home-assistant": (
      <path
        d="M22,33 L32,23 L42,33 M25,31 V42 H39 V31"
        stroke="#fff"
        strokeWidth={2.4}
        fill="none"
        strokeLinejoin="round"
      />
    ),
    telegram: (
      <path
        d="M21,25 h22 a3,3 0 0 1 3,3 v9 a3,3 0 0 1 -3,3 h-14 l-6,5 v-5 h-2 a3,3 0 0 1 -3,-3 v-9 a3,3 0 0 1 3,-3 z"
        stroke="#fff"
        strokeWidth={2.2}
        fill="none"
        strokeLinejoin="round"
      />
    ),
  };
  return (
    <>
      <rect width={a.w} height={a.h} rx={14} className="sys-svc" />
      <circle cx={32} cy={32} r={21} fill={color} />
      {icon[def.id] ?? <circle cx={32} cy={32} r={6} fill="#fff" />}
      <text x={62} y={host ? 29 : 37} className="sys-svc-name">
        {russian ? def.nameRu : def.name}
      </text>
      {host && (
        <text x={62} y={47} className="sys-svc-host">
          {host}
        </text>
      )}
    </>
  );
}

/** A part we have no drawing for: a plain board with its pins and their names. */
function Generic({ def, a, russian }: { def: PartDef | undefined; a: ArtGeom; russian: boolean }) {
  return (
    <>
      <rect
        width={a.w}
        height={a.h}
        rx={8}
        fill={a.draw === "generic-board" ? "#1f5d47" : "#33495e"}
        stroke="#00000055"
      />
      <text x={a.w / 2} y={24} textAnchor="middle" className="sys-generic-name">
        {def ? (russian ? def.nameRu : def.name) : "?"}
      </text>
      {a.pins.map((p, i) => (
        <g key={i}>
          <circle cx={p.x} cy={p.y} r={6} fill={GOLD} stroke={GOLD_D} />
          <circle cx={p.x} cy={p.y} r={3} fill={HOLE} />
          <text
            x={p.dir === "l" ? p.x + 11 : p.x - 11}
            y={p.y + 4}
            textAnchor={p.dir === "l" ? "start" : "end"}
            className="sys-generic-pin"
          >
            {p.label}
          </text>
        </g>
      ))}
    </>
  );
}

function Wokwi({ a, def, node, st }: { a: ArtGeom; def: PartDef; node: SysNode; st: State }) {
  const props: Record<string, string | number | boolean> = {};
  if (def.id === "led") {
    props.color = String(node.props?.color ?? def.props?.color ?? "red");
    props.value = st?.on === true;
  } else if (def.id === "button") {
    props.color = String(node.props?.color ?? "green");
    props.pressed = st?.pressed === true || st?.on === true;
  } else if (def.id === "buzzer") {
    props.hasSignal = st?.on === true;
  } else if (def.id === "servo") {
    props.angle = Number(st?.angle ?? 90);
  } else if (def.id === "lcd1602" || def.id === "lcd2004") {
    props.text = st?.shown !== undefined ? String(st.shown) : "";
  }
  const svg = useWokwi(a.draw, a.attrs, props);
  const glow = def.id === "led" && st?.on === true;
  const duty = typeof st?.duty === "number" ? st.duty : 100;
  return (
    <>
      {glow && (
        <circle
          cx={a.w / 2}
          cy={a.h * 0.32}
          r={Math.max(a.w, a.h) * 0.55}
          className="sys-led-glow"
          fill={String(props.color)}
          opacity={0.25 + (0.75 * duty) / 100}
        />
      )}
      {svg ? (
        <svg
          width={a.w}
          height={a.h}
          viewBox={svg.viewBox}
          overflow="visible"
          dangerouslySetInnerHTML={{ __html: svg.body }}
        />
      ) : (
        <rect width={a.w} height={a.h} rx={6} className="sys-art-loading" />
      )}
      {def.id === "buzzer" && st?.on === true && (
        <text x={a.w - 4} y={10} className="sys-buzz">
          ♪
        </text>
      )}
    </>
  );
}

/** The drawing of one part, at the node's origin. */
export function PartArt({
  def,
  node,
  art,
  st,
  russian,
}: {
  def: PartDef | undefined;
  node: SysNode;
  art: ArtGeom;
  st: State;
  russian: boolean;
}) {
  if (!def) return <Generic def={def} a={art} russian={russian} />;
  if (art.kind === "wokwi") return <Wokwi a={art} def={def} node={node} st={st} />;
  if (art.kind === "service") return <Service def={def} node={node} a={art} russian={russian} />;
  if (art.draw.startsWith("generic")) return <Generic def={def} a={art} russian={russian} />;
  const on = st?.on === true;
  const body = (() => {
    switch (art.draw) {
      case "pi5":
      case "pi4":
      case "pi3":
        return <Pi a={art} model={art.draw} />;
      case "pizero":
        return <PiZero a={art} />;
      case "jetson":
        return <Jetson a={art} />;
      case "esp32":
      case "esp32s3":
      case "esp32c3":
        return <Esp a={art} chip={art.draw} />;
      case "pico":
        return <Pico a={art} />;
      case "relay":
        return <Relay a={art} on={on} />;
      case "soil":
        return <Soil a={art} />;
      case "bme280":
        return (
          <Breakout a={art} pcb="#6b3fa0" w={13} h={11.5} labelY={8.3}>
            <rect
              x={5.25}
              y={2.2}
              width={2.5}
              height={2.5}
              rx={0.2}
              fill={SILVER}
              stroke={SILVER_D}
              strokeWidth={0.12}
            />
            <circle cx={6.1} cy={3} r={0.3} fill={HOLE} />
          </Breakout>
        );
      case "oled":
        return <Oled a={art} text={st?.shown !== undefined ? String(st.shown) : ""} />;
      case "ds18b20":
        return <Ds18b20 a={art} />;
      case "pump":
        return <Pump on={on} />;
      case "psu":
        return <Supply a={art} battery={false} />;
      case "battery":
        return <Supply a={art} battery />;
      case "breadboard":
        return <Breadboard a={art} />;
      case "psu12":
        return <Supply a={art} battery={false} volts={12} />;
      case "divider":
        return <Divider a={art} />;
      case "reed":
        return <Reed a={art} on={on} />;
      case "float":
        return <Float a={art} on={on} />;
      case "ttp223":
        return <Ttp223 a={art} on={Number(st?.touch ?? 0) > 0.5} />;
      case "buzzer-module":
        return <BuzzerModule a={art} on={on} />;
      case "ws2812":
        return <Strip a={art} color={typeof st?.color === "string" ? st.color : undefined} />;
      case "tm1637":
        return <Tm1637 a={art} text={st?.shown !== undefined ? String(st.shown) : ""} />;
      case "ina219":
        return <Ina219 a={art} />;
      case "ads1115":
        return <Ads1115 a={art} />;
      case "rc522":
        return <Rc522 a={art} card={typeof st?.card === "string" ? st.card : undefined} />;
      case "l298n":
        return <L298n a={art} />;
      case "dc-motor":
        return <DcMotor a={art} dir={Number(st?.dir ?? 0)} speed={Number(st?.speed ?? 0)} />;
      case "stepper":
        return <Stepper a={art} angle={Number(st?.angle ?? 0)} />;
      case "fan":
        return <Fan a={art} on={on} />;
      case "lock":
        return <Lock a={art} on={on} />;
      case "heater":
        return <Heater a={art} on={on} />;
      case "grow-light":
        return <GrowLight a={art} on={on} />;
      default:
        return null;
    }
  })();
  return (
    <svg
      width={art.w}
      height={art.h}
      viewBox={`0 0 ${art.w / MM} ${art.h / MM}`}
      overflow="visible"
    >
      {body}
    </svg>
  );
}
