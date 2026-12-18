import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorOf } from "../api";
import { useT } from "../i18n";
import type { Session } from "../session";
import { gpioApi, type HeaderPin } from "./api";

export interface PinMapDoc {
  label: string;
  /** Header position (BCM number of the same position on a Pi) → [gpiochip, line]. */
  lines: Record<string, [number, number]>;
}

export const pinMapApi = {
  get: (profileId: string) => invoke<PinMapDoc>("gpio_map_get", { profileId }),
  set: (id: number, map: PinMapDoc) => invoke<void>("gpio_map_set", { id, map }),
};

type Row = { chip: string; line: string };
const EMPTY: Row = { chip: "", line: "" };

/**
 * Which gpiochip line is on which pin of a Raspberry Pi compatible header. BoardIt does not
 * guess it: the numbers come from the board's documentation, `gpioinfo` helps to find them.
 */
export function PinMapEditor({
  session,
  header,
  onSaved,
}: {
  session: Session;
  header: HeaderPin[];
  onSaved: () => void;
}) {
  const { t } = useT();
  const [label, setLabel] = useState("");
  const [rows, setRows] = useState<Record<number, Row>>({});
  const [info, setInfo] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const signal = header.flatMap((p) =>
    p.kind === "gpio" ? [{ physical: p.physical, pos: p.bcm }] : [],
  );

  useEffect(() => {
    pinMapApi.get(session.info.profileId).then(
      (m) => {
        setLabel(m.label || session.board?.label || "");
        const r: Record<number, Row> = {};
        for (const [pos, [chip, line]] of Object.entries(m.lines ?? {}))
          r[Number(pos)] = { chip: String(chip), line: String(line) };
        setRows(r);
      },
      () => {},
    );
  }, [session.info.profileId, session.board?.label]);

  const readLines = async () => {
    setBusy(true);
    try {
      const r = await gpioApi.exec(session.info.id, "gpioinfo 2>&1 | head -n 600");
      setInfo(r.stdout.trim() || r.stderr.trim() || t("pinmap.noGpioinfo"));
    } catch (e) {
      setError(errorOf(e).message);
    } finally {
      setBusy(false);
    }
  };

  const save = async () => {
    setError(null);
    const lines: PinMapDoc["lines"] = {};
    for (const [pos, r] of Object.entries(rows)) {
      if (r.chip.trim() === "" && r.line.trim() === "") continue;
      const chip = Number(r.chip);
      const line = Number(r.line);
      if (!Number.isInteger(chip) || !Number.isInteger(line) || chip < 0 || line < 0) {
        setError(t("pinmap.bad", { pos }));
        return;
      }
      lines[pos] = [chip, line];
    }
    setBusy(true);
    try {
      await pinMapApi.set(session.info.id, { label: label.trim(), lines });
      onSaved();
    } catch (e) {
      setError(errorOf(e).message);
    } finally {
      setBusy(false);
    }
  };

  const set = (pos: number, key: keyof Row, v: string) =>
    setRows((r) => ({ ...r, [pos]: { ...EMPTY, ...r[pos], [key]: v } }));

  return (
    <div className="pinmap board-scroll">
      <h3>{t("pinmap.title")}</h3>
      <p className="muted">{t("pinmap.why")}</p>
      {error && <div className="notice error">{error}</div>}
      <div className="row">
        <label>
          {t("pinmap.label")}{" "}
          <input value={label} maxLength={64} onChange={(e) => setLabel(e.target.value)} />
        </label>
        <button onClick={() => void readLines()} disabled={busy}>
          {t("pinmap.read")}
        </button>
      </div>
      {info && <pre className="pinmap-info">{info}</pre>}
      <table className="board-table pinmap-table">
        <thead>
          <tr>
            <th>{t("pinmap.physical")}</th>
            <th>{t("pinmap.chip")}</th>
            <th>{t("pinmap.line")}</th>
          </tr>
        </thead>
        <tbody>
          {signal.map(({ physical, pos }) => (
            <tr key={pos}>
              <td>{t("pinmap.pin", { n: physical })}</td>
              <td>
                <input
                  inputMode="numeric"
                  aria-label={t("pinmap.chipOf", { n: physical })}
                  value={rows[pos]?.chip ?? ""}
                  onChange={(e) => set(pos, "chip", e.target.value)}
                />
              </td>
              <td>
                <input
                  inputMode="numeric"
                  aria-label={t("pinmap.lineOf", { n: physical })}
                  value={rows[pos]?.line ?? ""}
                  onChange={(e) => set(pos, "line", e.target.value)}
                />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="muted small">{t("pinmap.safety")}</p>
      <button className="primary" onClick={() => void save()} disabled={busy}>
        {t("pinmap.save")}
      </button>
    </div>
  );
}
