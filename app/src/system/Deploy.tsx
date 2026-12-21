import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorOf } from "../api";
import { PasswordDialog, runConfirmed } from "../board/actions";
import { boardApi } from "../board/api";
import { espApi, type BuildEvent, type SavedEsp } from "../esp/api";
import { useSavedEsp } from "../esp/saved";
import { gpioApi } from "../gpio/api";
import { useT } from "../i18n";
import type { Session } from "../session";
import type { Binding, Deployed, Finding, Need, PartDef, RunMode, System } from "./api";
import { systemApi } from "./api";
import type { GuideId } from "./guides";
import type { JournalApi } from "./Journal";
import { lineDiff } from "./Panels";

/** One program to send, from the canvas or from an earlier deploy. */
export interface DeployItem {
  node: string;
  label: string;
  part: string;
  target?: Binding;
  /** Where it goes: a path in the Pi user's home, `main.py` on MicroPython, a sketch name. */
  file: string;
  code: string;
  lang: string;
  needs: Need[];
  fqbn?: string;
  /** How it ran last time (a rollback repeats it). */
  run?: RunMode;
}

type Kind = "pi" | "mpSerial" | "mpNet" | "sketch";
type Level = "ok" | "warn" | "bad";
interface Check {
  level: Level;
  text: string;
  guide?: GuideId;
}

/** A systemd unit name for a node's program: ASCII only, the same on every deploy. */
export function unitName(file: string, sysName: string, node: string): string {
  const seg = file.split("/").slice(-2, -1)[0] ?? "";
  const hash = (text: string) => {
    let h = 0;
    for (const c of text) h = (h * 31 + c.codePointAt(0)!) >>> 0;
    return h.toString(16);
  };
  let base = seg
    .toLowerCase()
    .replace(/[^a-z0-9-]+/g, "-")
    .replace(/^-+|-+$/g, "");
  if (base.length < 2) {
    base = "s" + hash(sysName);
  } else if (/[^a-z0-9_ -]/i.test(seg)) {
    // Letters were dropped ("проверка-boardit" → "boardit"): keep two such systems apart.
    base = `${base.slice(0, 31)}-${hash(seg)}`;
  }
  const id = node.toLowerCase().replace(/[^a-z0-9]+/g, "");
  return `boardit-${base.slice(0, 40)}-${id}`;
}

/** The Pi folder of a program: `~/boardit/<system>/`. */
const folderOf = (file: string) => file.split("/").slice(0, -1).join("/");
export const venvOf = (file: string) => `~/${folderOf(file)}/.venv/bin/python`;

/** Interfaces a Pi program uses, read from its code. */
export function interfacesOf(code: string): ("i2c" | "spi" | "onewire")[] {
  const out: ("i2c" | "spi" | "onewire")[] = [];
  if (/SMBus|smbus|luma\.core\.interface\.serial import i2c|busio\.I2C/.test(code)) out.push("i2c");
  if (/SimpleMFRC522|spidev/.test(code)) out.push("spi");
  if (/w1_slave|w1thermsensor/.test(code)) out.push("onewire");
  return out;
}

/** Part ids of the Pi boards → the models the board can say it is. */
const PI_MODELS: Record<string, string[]> = {
  rpi5: ["pi5", "pi500", "cm5"],
  rpi4: ["pi4", "pi400", "cm4"],
  rpi3: ["pi3"],
  rpizero2w: ["zero2W"],
};

const kindOf = (it: DeployItem): Kind | null => {
  const b = it.target;
  if (!b) return null;
  if (b.kind === "profile") return it.lang === "python" ? "pi" : null;
  if (it.lang === "arduino") return b.kind === "espPort" ? "sketch" : null;
  if (it.lang === "micropython") return b.kind === "espPort" ? "mpSerial" : "mpNet";
  return null;
};

interface Row {
  it: DeployItem;
  kind: Kind | null;
  skip?: string;
  /** Skipped only because its board is not connected. */
  offline?: boolean;
  session?: Session;
  checks: Check[];
  checking: boolean;
  missing: Need[];
  /** Install what is missing (pip into the venv, mip on the ESP) before the program. */
  install: boolean;
  mode: RunMode;
  password: string;
  log: string[];
  result?: { ok: boolean; error?: string };
}

export function DeployDialog(p: {
  sys: System;
  file: string | null;
  items: DeployItem[];
  title: string;
  intro: string;
  defs: Map<string, PartDef>;
  findings: Finding[];
  sessionFor: (profileId: string) => Session | undefined;
  /** Connects a saved board without leaving the System page. */
  onConnect?: (profileId: string) => Promise<boolean>;
  espPorts: string[];
  checklistLeft: number;
  journal: JournalApi;
  onGuide: (id: GuideId) => void;
  onChecklist: () => void;
  onClose: () => void;
  onDone: (done: Deployed[], modes: Record<string, RunMode>) => void;
}) {
  const { t, td } = useT();
  const [savedEsp] = useSavedEsp();
  const [rows, setRows] = useState<Row[]>(() =>
    p.items.map((it) => {
      const kind = kindOf(it);
      const row: Row = {
        it,
        kind,
        checks: [],
        checking: kind !== null,
        missing: [],
        install: false,
        mode:
          kind === "pi"
            ? (it.run ?? p.sys.deploy?.[it.node] ?? "run")
            : kind === "sketch"
              ? "flash"
              : "file",
        password: "",
        log: [],
      };
      if (!it.target) row.skip = t("system.deploy.unbound", { node: it.label });
      else if (!kind) row.skip = t("system.deploy.unsupported", { node: it.label });
      else if (kind === "pi") {
        const s = it.target.kind === "profile" ? p.sessionFor(it.target.id) : undefined;
        if (!s || s.isVirtual) {
          row.skip = t("system.deploy.offline", { node: it.label });
          row.offline = true;
        } else row.session = s;
      }
      if (row.skip) row.checking = false;
      return row;
    }),
  );
  const [phase, setPhase] = useState<"plan" | "running" | "done">("plan");
  const [anyway, setAnyway] = useState(false);
  const [folders, setFolders] = useState<Record<string, string>>({});
  const [askPw, setAskPw] = useState<{
    wrong: boolean;
    user: string;
    resolve: (pw: string | null) => void;
  } | null>(null);
  const rowsRef = useRef(rows);
  useEffect(() => {
    rowsRef.current = rows;
  }, [rows]);

  const patch = (node: string, f: (r: Row) => Partial<Row>) =>
    setRows((rs) => rs.map((r) => (r.it.node === node ? { ...r, ...f(r) } : r)));
  const say = (node: string, line: string) => patch(node, (r) => ({ log: [...r.log, line] }));

  const password = (user: string) => (wrong: boolean) =>
    new Promise<string | null>((resolve) => setAskPw({ wrong, user, resolve }));

  // ---------- Checks before anything is sent (read only) ----------
  const preflight = async (r: Row): Promise<Pick<Row, "checks" | "missing">> => {
    const checks: Check[] = [];
    const missing: Need[] = [];
    const it = r.it;
    try {
      if (r.kind === "pi" && r.session) {
        const s = r.session;
        const id = s.info.id;
        const model = s.board?.family.kind === "raspberryPi" ? s.board.family.model : null;
        const want = PI_MODELS[it.part];
        if (want && model && !want.includes(model))
          checks.push({
            level: "warn",
            text: t("system.preflight.model", {
              board: s.board?.label ?? model,
              part: p.defs.get(it.part)?.name ?? it.part,
            }),
          });
        const ifaces = interfacesOf(it.code);
        if (ifaces.length) {
          const on = await runConfirmed<Record<string, boolean | null>>(
            id,
            "config.interfaces",
            {},
            password(s.info.user),
          ).catch(() => null);
          for (const i of ifaces) {
            if (on && on[i] === false)
              checks.push({
                level: "bad",
                text: t("system.preflight.iface", { iface: i.toUpperCase() }),
                guide: "check",
              });
          }
        }
        if (ifaces.includes("i2c")) {
          const expected = i2cExpected(p.sys, p.defs, it.node);
          if (expected.length) {
            const r2 = await gpioApi
              .call<{ found?: number[] }>(id, { op: "i2c_scan", bus: 1 })
              .catch(() => null);
            const found = r2?.ok ? (r2.found ?? []) : null;
            for (const e of expected) {
              if (found && !found.includes(e.addr))
                checks.push({
                  level: "warn",
                  text: t("system.preflight.i2cMissing", {
                    part: e.label,
                    addr: "0x" + e.addr.toString(16),
                  }),
                  guide: "check",
                });
            }
            if (found && expected.every((e) => found.includes(e.addr)))
              checks.push({
                level: "ok",
                text: t("system.preflight.i2cOk", { n: expected.length }),
              });
          }
        }
        const used = gpioOf(p.sys, it.node);
        if (used.length) {
          const st = await gpioApi
            .call<{ state?: { pins: { pin: number; locked: string | null }[] } }>(id, {
              op: "state",
            })
            .catch(() => null);
          for (const pin of st?.state?.pins ?? []) {
            if (used.includes(pin.pin) && pin.locked?.startsWith("used:"))
              checks.push({
                level: "warn",
                text: t("system.preflight.gpioBusy", { pin: pin.pin, by: pin.locked.slice(5) }),
              });
          }
        }
        const mods = it.needs.filter((n) => n.kind === "pip" || n.kind === "apt");
        if (mods.length) {
          const d = await runConfirmed<{ missing: string[] }>(
            id,
            "app.deps",
            { python: venvOf(it.file), modules: [...new Set(mods.map((n) => n.module))].join(" ") },
            password(s.info.user),
          ).catch(() => null);
          for (const m of d?.missing ?? []) {
            const need = mods.find((n) => n.module === m);
            if (need) missing.push(need);
          }
          if (d && !d.missing.length)
            checks.push({ level: "ok", text: t("system.preflight.depsOk") });
        }
      }
      if (r.kind === "mpSerial" || r.kind === "sketch") {
        const port = it.target?.kind === "espPort" ? it.target.port : "";
        checks.push(
          p.espPorts.includes(port)
            ? { level: "ok", text: t("system.preflight.port", { port }) }
            : { level: "bad", text: t("system.preflight.noPort", { port }), guide: "connect" },
        );
        if (r.kind === "mpSerial") missing.push(...it.needs.filter((n) => n.kind === "mip"));
      }
      if (r.kind === "sketch") {
        const tools = (await espApi.project(".").catch(() => null))?.tools;
        if (!tools?.arduinoCli)
          checks.push({
            level: "bad",
            text: t("system.preflight.noArduinoCli"),
            guide: "flashEsp",
          });
        else missing.push(...it.needs.filter((n) => n.kind === "core" || n.kind === "lib"));
      }
      if (r.kind === "mpNet") {
        missing.push(...it.needs.filter((n) => n.kind === "mip"));
        checks.push({ level: "warn", text: t("system.preflight.webrepl"), guide: "flashEsp" });
      }
      for (const n of it.needs.filter((x) => x.kind === "unknown"))
        checks.push({
          level: "warn",
          text: t("system.preflight.unknownNeed", { module: n.module }),
        });
    } catch (e) {
      checks.push({ level: "warn", text: errorOf(e).message });
    }
    return { checks, missing };
  };

  useEffect(() => {
    let gone = false;
    const sketches = rowsRef.current.some((r) => r.kind === "sketch" && !r.skip);
    if (sketches && p.file)
      void systemApi
        .codeFolder(p.file, p.sys)
        .then((f) => !gone && setFolders(f.nodes))
        .catch(() => {});
    for (const r of rowsRef.current) {
      if (r.skip || !r.kind) continue;
      void preflight(r).then((res) => {
        if (!gone) patch(r.it.node, () => ({ ...res, checking: false }));
      });
    }
    return () => {
      gone = true;
    };
    // Once, when the window opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // A board connected from this window: its row comes alive and is checked.
  const [connecting, setConnecting] = useState<string | null>(null);
  const [connectFailed, setConnectFailed] = useState<string | null>(null);
  useEffect(() => {
    if (phase !== "plan") return;
    for (const r of rows) {
      if (!r.offline || r.it.target?.kind !== "profile") continue;
      const s = p.sessionFor(r.it.target.id);
      if (!s || s.isVirtual) continue;
      const live: Row = { ...r, skip: undefined, offline: false, session: s, checking: true };
      void Promise.resolve()
        .then(() => {
          patch(r.it.node, () => live);
          return preflight(live);
        })
        .then((res) => patch(r.it.node, () => ({ ...res, checking: false })));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p.sessionFor, phase]);

  // ---------- Installing what is missing, on the user's click ----------
  const installNow = async (r: Row) => {
    const it = r.it;
    try {
      if (r.kind === "pi" && r.session) {
        const id = r.session.info.id;
        const pip = r.missing.filter((n) => n.kind === "pip");
        if (pip.length) {
          say(it.node, t("system.deploy.venv"));
          await runConfirmed(
            id,
            "py.venv_create",
            { path: `~/${folderOf(it.file)}/.venv`, system_site: "yes" },
            password(r.session.info.user),
          ).catch((e) => {
            if (!errorOf(e).message.includes("already a venv")) throw e;
          });
          say(it.node, "pip install " + pip.map((n) => n.name).join(" "));
          await new Promise<void>((resolve, reject) => {
            void streamRecipe(
              id,
              "py.pip",
              {
                action: "install",
                python: venvOf(it.file),
                packages: pip.map((n) => n.name).join(" "),
              },
              (line) => say(it.node, line),
              resolve,
              reject,
            );
          });
        }
      }
      if (r.kind === "sketch") {
        for (const n of r.missing) {
          await new Promise<void>((resolve, reject) => {
            void espApi
              .arduinoInstall(n.kind === "core" ? "core" : "lib", n.name, (e: BuildEvent) => {
                if (e.type === "line") say(it.node, e.data);
                else (e.ok ? resolve : () => reject(new Error(n.name)))();
              })
              .catch(reject);
          });
        }
      }
      patch(it.node, (x) => ({
        missing: x.missing.filter((n) => n.kind === "apt" || n.kind === "mip"),
      }));
    } catch (e) {
      say(it.node, "✕ " + errorOf(e).message);
    }
  };

  // ---------- Sending ----------
  const runOne = async (r: Row): Promise<Deployed> => {
    const it = r.it;
    const rec: Deployed = {
      node: it.node,
      label: it.label,
      target: it.target!,
      file: it.file,
      code: it.code,
      run: r.mode,
      ok: false,
    };
    const unit = unitName(it.file, p.sys.name, it.node);
    if (r.kind === "pi" && r.session) {
      const s = r.session;
      const id = s.info.id;
      const home = await api.filesHome(id);
      let dir = home;
      for (const part of it.file.split("/").slice(0, -1)) {
        dir = `${dir}/${part}`;
        await api.mkdir(id, dir).catch(() => {});
      }
      await api.writeText(id, `${home}/${it.file}`, it.code);
      say(it.node, t("system.deploy.copied", { file: `~/${it.file}` }));
      const st = await runConfirmed<{ mode: string }>(
        id,
        "app.status",
        { unit },
        password(s.info.user),
      );
      if (st?.mode === "service" && r.mode !== "service") {
        await runConfirmed(id, "app.service_remove", { unit }, password(s.info.user));
        say(it.node, t("system.deploy.serviceRemoved"));
      }
      if (st?.mode === "run" && r.mode === "copy")
        await runConfirmed(id, "app.stop", { unit }, password(s.info.user));
      const py = venvOf(it.file);
      if (r.mode === "run") {
        const res = await runConfirmed<{ state: string }>(
          id,
          "app.run",
          { unit, file: `~/${it.file}`, python: py },
          password(s.info.user),
        );
        say(it.node, t("system.deploy.started", { state: res?.state ?? "?" }));
      } else if (r.mode === "service") {
        const res = await runConfirmed<{ state: string }>(
          id,
          "app.service_install",
          { unit, file: `~/${it.file}`, python: py, title: `${p.sys.name} — ${it.label}` },
          password(s.info.user),
        );
        if (res === null) throw new Error(t("system.deploy.noSudo"));
        say(it.node, t("system.deploy.service", { unit, state: res.state }));
      }
      if (r.mode !== "copy")
        void p.journal.start(it.node, it.label, { kind: "board", session: id, unit });
    } else if (r.kind === "mpSerial") {
      const port = it.target?.kind === "espPort" ? it.target.port : "";
      if (r.install)
        for (const n of r.missing.filter((x) => x.kind === "mip")) {
          say(it.node, `mip.install("${n.name}")`);
          const out = await espApi.exec(port, `import mip\nmip.install(${JSON.stringify(n.name)})`);
          if (out.trim()) say(it.node, out.trim());
        }
      await espApi.fsWrite(port, "/main.py", it.code);
      say(it.node, t("system.deploy.written", { file: "/main.py", where: port }));
      await p.journal.start(it.node, it.label, { kind: "serial", port });
      await espApi.softReboot(port);
      say(it.node, t("system.deploy.restarted"));
    } else if (r.kind === "mpNet" && it.target?.kind === "espNet") {
      await espApi.webreplPut(
        it.target.host,
        it.target.port ?? null,
        r.password,
        "main.py",
        it.code,
      );
      say(it.node, t("system.deploy.written", { file: "main.py", where: it.target.host }));
    } else if (r.kind === "sketch") {
      const port = it.target?.kind === "espPort" ? it.target.port : "";
      const dir = folders[it.node];
      if (!dir) throw new Error(t("system.deploy.noFolder"));
      p.journal.stop(it.node);
      const ok = await new Promise<boolean>((resolve, reject) => {
        void espApi
          .build(dir, it.fqbn ?? null, port, (e) => {
            if (e.type === "line") say(it.node, e.data);
            else {
              for (const pr of e.problems) say(it.node, `${pr.file}:${pr.line}: ${pr.message}`);
              resolve(e.ok);
            }
          })
          .catch(reject);
      });
      if (!ok) throw new Error(t("system.deploy.buildFailed"));
      await p.journal.start(it.node, it.label, { kind: "serial", port });
    }
    rec.ok = true;
    return rec;
  };

  const go = async () => {
    setPhase("running");
    const done: Deployed[] = [];
    for (const r of rowsRef.current) {
      if (r.skip || !r.kind) continue;
      if (r.kind === "pi" && r.install && r.missing.some((n) => n.kind === "pip"))
        await installNow(r);
      try {
        const rec = await runOne(rowsRef.current.find((x) => x.it.node === r.it.node)!);
        done.push(rec);
        patch(r.it.node, () => ({ result: { ok: true } }));
      } catch (e) {
        const error = errorOf(e).message;
        say(r.it.node, "✕ " + error);
        done.push({
          node: r.it.node,
          label: r.it.label,
          target: r.it.target!,
          file: r.it.file,
          code: r.it.code,
          run: r.mode,
          ok: false,
          error,
        });
        patch(r.it.node, () => ({ result: { ok: false, error } }));
      }
    }
    const modes: Record<string, RunMode> = {};
    for (const r of rowsRef.current) if (r.kind === "pi" && !r.skip) modes[r.it.node] = r.mode;
    p.onDone(done, modes);
    setPhase("done");
  };

  const active = rows.filter((r) => !r.skip && r.kind);
  const errors = p.findings.filter((f) => f.level === "error").length;
  const bad = active.some((r) => r.checks.some((c) => c.level === "bad"));
  const checking = active.some((r) => r.checking);
  const blocked = (errors > 0 || bad) && !anyway;
  const needsPw = active.some((r) => r.kind === "mpNet" && !r.password);

  const modeOptions = useMemo(
    () =>
      (["copy", "run", "service"] as const).map((m) => ({
        m,
        label: t(`system.deploy.mode.${m}`),
        hint: t(`system.deploy.modeHint.${m}`),
      })),
    [t],
  );

  return (
    <div className="modal-backdrop">
      <div className="modal sys-deploy">
        <div className="row">
          <h2>{p.title}</h2>
          <button
            className="link"
            onClick={() => p.onGuide(active.some((r) => r.kind === "pi") ? "deployPi" : "flashEsp")}
          >
            ? {t("guides.how")}
          </button>
        </div>
        <p className="muted">{p.intro}</p>
        {p.checklistLeft > 0 && phase === "plan" && (
          <p className="notice warn">
            {t("system.deploy.checklist", { n: p.checklistLeft })}{" "}
            <button className="link" onClick={p.onChecklist}>
              {t("system.deploy.openChecklist")}
            </button>
          </p>
        )}
        {errors > 0 && phase === "plan" && (
          <p className="notice error">{t("system.deploy.withErrors", { n: errors })}</p>
        )}
        <ul className="sys-deploy-rows">
          {rows.map((r) => (
            <li key={r.it.node} className={r.skip ? "skipped" : undefined}>
              <div className="row wrap">
                <b>{r.it.label}</b>
                <span className="muted small">
                  {targetText(r, t("system.deploy.boardOffline"), savedEsp)}
                </span>
                {r.result && (
                  <span className={r.result.ok ? "ok-text" : "error-text"}>
                    {r.result.ok ? "✓" : "✕"}
                  </span>
                )}
              </div>
              {r.skip && (
                <p className="muted small">
                  {r.skip}
                  {r.offline && p.onConnect && r.it.target?.kind === "profile" && (
                    <>
                      {" "}
                      <button
                        className="link"
                        disabled={connecting !== null}
                        onClick={() => {
                          const id = r.it.target?.kind === "profile" ? r.it.target.id : "";
                          setConnecting(r.it.node);
                          setConnectFailed(null);
                          void p.onConnect!(id)
                            .catch(() => false)
                            .then((ok) => {
                              setConnecting(null);
                              if (!ok) setConnectFailed(r.it.node);
                            });
                        }}
                      >
                        {connecting === r.it.node
                          ? t("system.deploy.connecting")
                          : t("system.deploy.connect")}
                      </button>
                    </>
                  )}
                </p>
              )}
              {r.skip && connectFailed === r.it.node && (
                <p className="error-text small">{t("system.deploy.connectFailed")}</p>
              )}
              {r.kind === "pi" && !r.skip && (
                <div
                  className="sys-deploy-modes"
                  role="radiogroup"
                  aria-label={t("system.deploy.howRun")}
                >
                  {modeOptions.map((o) => (
                    <label key={o.m} className="check" title={o.hint}>
                      <input
                        type="radio"
                        name={`mode-${r.it.node}`}
                        checked={r.mode === o.m}
                        disabled={phase !== "plan"}
                        onChange={() => patch(r.it.node, () => ({ mode: o.m }))}
                      />
                      {o.label}
                    </label>
                  ))}
                </div>
              )}
              {r.kind === "pi" && !r.skip && (
                <p className="muted small">{td(`system.deploy.modeHint.${r.mode}`)}</p>
              )}
              {r.kind === "mpNet" && !r.skip && (
                <label className="field">
                  {t("system.deploy.webreplPassword")}
                  <input
                    type="password"
                    autoComplete="off"
                    value={r.password}
                    disabled={phase !== "plan"}
                    onChange={(e) => patch(r.it.node, () => ({ password: e.target.value }))}
                  />
                </label>
              )}
              {r.checking && <p className="muted small">{t("system.preflight.checking")}</p>}
              {r.checks.length > 0 && (
                <ul className="sys-checks">
                  {r.checks.map((c, i) => (
                    <li key={i} className={c.level}>
                      {c.level === "ok" ? "✓" : c.level === "warn" ? "⚠" : "✕"} {c.text}
                      {c.guide && (
                        <button className="link" onClick={() => p.onGuide(c.guide!)}>
                          {t("guides.more")}
                        </button>
                      )}
                    </li>
                  ))}
                </ul>
              )}
              {r.missing.length > 0 && (
                <div className="sys-needs">
                  <span>{t("system.deploy.missing")}</span>
                  <ul>
                    {r.missing.map((n) => (
                      <li key={n.kind + n.name}>
                        <code>{needCommand(n)}</code>
                      </li>
                    ))}
                  </ul>
                  {r.missing.some((n) => n.kind !== "apt") && (
                    <label className="check">
                      <input
                        type="checkbox"
                        checked={r.install}
                        disabled={phase !== "plan"}
                        onChange={(e) => patch(r.it.node, () => ({ install: e.target.checked }))}
                      />
                      {t(
                        r.kind === "sketch"
                          ? "system.deploy.installHere"
                          : "system.deploy.installThere",
                      )}
                    </label>
                  )}
                  {r.missing.some((n) => n.kind === "apt") && (
                    <p className="muted small">{t("system.deploy.aptHint")}</p>
                  )}
                </div>
              )}
              {r.log.length > 0 && <pre className="sys-deploy-log">{r.log.join("\n")}</pre>}
            </li>
          ))}
        </ul>
        {(errors > 0 || bad) && phase === "plan" && (
          <label className="check">
            <input type="checkbox" checked={anyway} onChange={(e) => setAnyway(e.target.checked)} />
            {t("system.deploy.anyway")}
          </label>
        )}
        <div className="row end">
          <button onClick={p.onClose} disabled={phase === "running"}>
            {phase === "done" ? t("common.close") : t("common.cancel")}
          </button>
          {phase === "plan" && (
            <button
              className="primary"
              disabled={!active.length || checking || blocked || needsPw}
              onClick={() => {
                // Sketch libraries and cores go on this computer first.
                const sk = rowsRef.current.filter(
                  (r) => r.kind === "sketch" && r.install && r.missing.length,
                );
                void Promise.all(sk.map(installNow)).then(go);
              }}
            >
              {checking
                ? t("system.preflight.checking")
                : t("system.deploy.go", { n: active.length })}
            </button>
          )}
        </div>
      </div>
      {askPw && (
        <PasswordDialog
          wrong={askPw.wrong}
          user={askPw.user}
          onDone={(pw) => {
            askPw.resolve(pw);
            setAskPw(null);
          }}
        />
      )}
    </div>
  );
}

/** What to run by hand to get a missing thing. */
export function needCommand(n: Need): string {
  switch (n.kind) {
    case "pip":
      return `pip install ${n.name}`;
    case "apt":
      return `sudo apt install ${n.name}`;
    case "mip":
      return `mip.install("${n.name}")`;
    case "core":
      return `arduino-cli core install ${n.name}`;
    case "lib":
      return `arduino-cli lib install "${n.name}"`;
    default:
      return n.module;
  }
}

function targetText(r: Row, offline: string, saved: SavedEsp[]) {
  const b = r.it.target;
  if (!b) return "";
  if (b.kind === "profile") return r.session ? r.session.info.title : offline;
  if (b.kind === "espPort") {
    const mine = b.board ? saved.find((x) => x.id === b.board) : undefined;
    return mine ? `${mine.name} · ${b.port}` : b.port;
  }
  return `${b.host}${b.port ? ":" + b.port : ""} (WebREPL)`;
}

/** I2C parts wired to this board and the address each should answer at. */
export function i2cExpected(sys: System, defs: Map<string, PartDef>, board: string) {
  const out: { label: string; addr: number }[] = [];
  for (const o of sys.nodes) {
    const d = defs.get(o.part);
    if (!d?.i2c?.length) continue;
    const wired = sys.wires.some(
      (w) => (w.a.node === o.id && w.b.node === board) || (w.b.node === o.id && w.a.node === board),
    );
    if (wired) out.push({ label: o.label, addr: Number(o.props?.address ?? d.i2c[0]) });
  }
  return out;
}

/** GPIO numbers of a board that the canvas wires to something. */
export function gpioOf(sys: System, board: string): number[] {
  const pins = new Set<number>();
  for (const w of sys.wires)
    for (const e of [w.a, w.b])
      if (e.node === board) {
        const m = /^GPIO(\d+)$/.exec(e.pin);
        if (m) pins.add(Number(m[1]));
      }
  return [...pins].sort((a, b) => a - b);
}

/** A streamed recipe: its lines as they come, then its end. */
function streamRecipe(
  id: number,
  recipe: string,
  params: Record<string, string>,
  line: (l: string) => void,
  done: () => void,
  fail: (e: Error) => void,
) {
  let tail = "";
  return boardApi
    .stream(id, recipe, params, (m) => {
      if (m.type === "text") {
        const all = (tail + m.data).split("\n");
        tail = all.pop() ?? "";
        all.filter(Boolean).forEach(line);
      } else if (m.type === "end") {
        if (tail) line(tail);
        if (m.code === 0) done();
        else fail(new Error(m.error ?? `exit ${m.code}`));
      }
    })
    .catch(fail);
}

/** sha256 of a text, hex, as `sha256sum` prints it. */
export async function sha256(text: string): Promise<string> {
  const d = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(d)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/**
 * A deployed node's program in the inspector: is it running, stop / restart / logs, and whether
 * the board still has what the canvas makes now.
 */
export function ProgramBox(p: {
  sys: System;
  node: string;
  /** Where a target is now (a saved ESP may have moved to another port since). */
  resolve?: (b: Binding) => Binding;
  file: string | null;
  session?: Session;
  tick: number;
  journal: JournalApi;
  onDeploy: (node: string) => void;
  onShowJournal: () => void;
}) {
  const { t, td } = useT();
  const [last, setLast] = useState<Deployed | null>(null);
  const [now, setNow] = useState<string | null>(null);
  const [status, setStatus] = useState<{ mode: string; state: string } | null>(null);
  const [onBoard, setOnBoard] = useState<"same" | "other" | "missing" | null>(null);
  const [busy, setBusy] = useState(false);
  const [diff, setDiff] = useState(false);
  const [msg, setMsg] = useState("");
  const [askPw, setAskPw] = useState<{
    wrong: boolean;
    resolve: (pw: string | null) => void;
  } | null>(null);
  const n = p.sys.nodes.find((x) => x.id === p.node);
  const label = n?.label ?? p.node;
  const unit = last ? unitName(last.file, p.sys.name, p.node) : "";
  const id = p.session && !p.session.isVirtual ? p.session.info.id : null;
  const pw = (wrong: boolean) =>
    new Promise<string | null>((resolve) => setAskPw({ wrong, resolve }));

  useEffect(() => {
    let gone = false;
    if (p.file)
      void systemApi
        .deploys(p.file)
        .then((list) => {
          const rec =
            list.flatMap((d) => d.items).find((it) => it.node === p.node && it.ok) ?? null;
          if (!gone) setLast(rec);
        })
        .catch(() => {});
    void systemApi
      .code(p.sys)
      .then((ps) => !gone && setNow(ps.find((x) => x.node === p.node)?.code ?? null))
      .catch(() => {});
    return () => {
      gone = true;
    };
    // The canvas changes often: the code is read again when the node, file or deploys change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p.node, p.file, p.tick]);

  useEffect(() => {
    if (id === null || !unit || last?.target.kind !== "profile") return;
    let gone = false;
    void runConfirmed<{ mode: string; state: string }>(id, "app.status", { unit }, pw)
      .then((s) => !gone && setStatus(s))
      .catch(() => {});
    return () => {
      gone = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, unit, p.tick]);

  if (!last) return null;
  const changed = now !== null && now !== last.code;

  const act = async (recipe: "app.stop" | "app.run" | "app.service_install") => {
    if (id === null) return;
    setBusy(true);
    setMsg("");
    try {
      if (recipe === "app.stop" && status?.mode === "service") {
        await runConfirmed(id, "app.service_remove", { unit }, pw);
      } else if (recipe === "app.stop") {
        await runConfirmed(id, "app.stop", { unit }, pw);
      } else {
        const params = { unit, file: `~/${last.file}`, python: venvOf(last.file) };
        await runConfirmed(
          id,
          status?.mode === "service" ? "app.service_install" : "app.run",
          status?.mode === "service" ? { ...params, title: `${p.sys.name} — ${label}` } : params,
          pw,
        );
        void p.journal.start(p.node, label, { kind: "board", session: id, unit });
      }
      setStatus(
        await runConfirmed<{ mode: string; state: string }>(id, "app.status", { unit }, pw),
      );
    } catch (e) {
      setMsg(errorOf(e).message);
    } finally {
      setBusy(false);
    }
  };

  const compare = async () => {
    setBusy(true);
    setMsg("");
    try {
      if (last.target.kind === "profile" && id !== null) {
        const r = await runConfirmed<{ sha256: string | null }>(
          id,
          "app.hash",
          { file: `~/${last.file}` },
          pw,
        );
        const want = await sha256(last.code);
        setOnBoard(!r?.sha256 ? "missing" : r.sha256 === want ? "same" : "other");
      } else if (last.target.kind === "espPort") {
        const at = p.resolve?.(last.target) ?? last.target;
        const port = at.kind === "espPort" ? at.port : last.target.port;
        const out = await espApi.exec(port, "print(open('main.py').read(),end='')");
        setOnBoard(out === last.code ? "same" : "other");
      }
    } catch (e) {
      setMsg(errorOf(e).message);
    } finally {
      setBusy(false);
    }
  };

  const running = status?.state === "active" || status?.state === "running";
  return (
    <div className="sys-program">
      <h4>{t("system.program.title")}</h4>
      <p className="small">
        {t("system.program.last", { how: td(`system.deploy.mode.${last.run || "copy"}`) })}
        {status && (
          <>
            {" · "}
            <span
              className={running ? "ok-text" : status.state === "failed" ? "error-text" : "muted"}
            >
              {td(
                `system.program.state.${running ? "running" : status.state === "failed" ? "failed" : "stopped"}`,
              )}
            </span>
          </>
        )}
      </p>
      {changed && <p className="notice warn small">{t("system.program.stale")}</p>}
      {onBoard === "other" && (
        <p className="notice warn small">{t("system.program.boardChanged")}</p>
      )}
      {onBoard === "missing" && (
        <p className="notice warn small">{t("system.program.boardMissing")}</p>
      )}
      {onBoard === "same" && <p className="ok-text small">{t("system.program.boardSame")}</p>}
      <div className="row wrap">
        {last.target.kind === "profile" && status && status.mode !== "none" && (
          <>
            <button disabled={busy || id === null} onClick={() => void act("app.stop")}>
              {t(
                status.mode === "service" ? "system.program.removeService" : "system.program.stop",
              )}
            </button>
            <button disabled={busy || id === null} onClick={() => void act("app.run")}>
              {t("system.program.restart")}
            </button>
          </>
        )}
        {last.target.kind === "profile" && status?.mode === "none" && (
          <button disabled={busy || id === null} onClick={() => void act("app.run")}>
            {t("system.program.start")}
          </button>
        )}
        {last.target.kind === "profile" && id !== null && (
          <button
            disabled={busy}
            onClick={() => {
              void p.journal.start(p.node, label, { kind: "board", session: id, unit });
              p.onShowJournal();
            }}
          >
            {t("system.program.logs")}
          </button>
        )}
        {(last.target.kind === "espPort" || (last.target.kind === "profile" && id !== null)) && (
          <button
            disabled={busy}
            onClick={() => void compare()}
            title={t("system.program.compareHint")}
          >
            {t("system.program.compare")}
          </button>
        )}
        {changed && (
          <button className="link" onClick={() => setDiff(!diff)}>
            {diff ? t("common.close") : t("system.deploy.diff")}
          </button>
        )}
        <button className={changed ? "primary" : undefined} onClick={() => p.onDeploy(p.node)}>
          {t("system.program.deployNode")}
        </button>
      </div>
      {diff && changed && now !== null && (
        <pre className="sys-diff">
          {lineDiff(last.code, now).map((l, i) => (
            <div key={i} className={l.kind === "+" ? "add" : l.kind === "-" ? "del" : ""}>
              {l.kind} {l.text}
            </div>
          ))}
        </pre>
      )}
      {msg && <p className="error-text small">{msg}</p>}
      {askPw && (
        <PasswordDialog
          wrong={askPw.wrong}
          user={p.session?.info.user ?? ""}
          onDone={(v) => {
            askPw.resolve(v);
            setAskPw(null);
          }}
        />
      )}
    </div>
  );
}
