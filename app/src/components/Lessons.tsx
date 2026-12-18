import { useCallback, useEffect, useRef, useState } from "react";
import { errorOf } from "../api";
import { useT } from "../i18n";
import type { TKey } from "../i18n/translate";
import { VIRTUAL_ID, type Session } from "../session";
import { gpioApi, type Advice, type BoardGpio, type GpioRequest, type Part } from "../gpio/api";
import { VirtualParts } from "../gpio/Scenarios";
import { useBoardActions } from "../board/actions";
import { boardApi } from "../board/api";
import { useEscape } from "../ui/useEscape";

type LessonId = "led" | "button" | "servo" | "temp";

interface Lesson {
  id: LessonId;
  parts: Part[];
  /** The wiring, step by step: lesson text keys. */
  wiring: TKey[];
}

const LESSONS: Lesson[] = [
  {
    id: "led",
    // 4 mA gives the classic 330 Ω the steps name: bright enough, gentle on the pin.
    parts: [{ id: "led", kind: "led", pin: 17, name: "", currentMa: 4 }],
    wiring: ["lessons.led.w1", "lessons.led.w2", "lessons.led.w3"],
  },
  {
    id: "button",
    parts: [{ id: "btn", kind: "button", pin: 27, name: "" }],
    wiring: ["lessons.button.w1", "lessons.button.w2"],
  },
  {
    id: "servo",
    parts: [{ id: "servo", kind: "servo", pin: 18, name: "" }],
    wiring: ["lessons.servo.w1", "lessons.servo.w2", "lessons.servo.w3"],
  },
  {
    id: "temp",
    parts: [{ id: "temp", kind: "ds18b20", pin: 4, name: "DS18B20" }],
    wiring: ["lessons.temp.w1", "lessons.temp.w2", "lessons.temp.w3"],
  },
];

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Step 2: the same circuit on the board without hardware. */
function VirtualTry({ lesson, onDone }: { lesson: Lesson; onDone: () => void }) {
  const { t, td } = useT();
  const [msg, setMsg] = useState<string | null>(null);
  const [ok, setOk] = useState(false);
  const part = lesson.parts[0];

  useEffect(() => {
    void gpioApi.unlock(VIRTUAL_ID, true);
    if (lesson.id === "button")
      void gpioApi.call(VIRTUAL_ID, { op: "input", pin: part.pin, pull: "up" });
    return () => void gpioApi.unlock(VIRTUAL_ID, false);
  }, [lesson.id, part.pin]);

  // The button lesson passes when the pin is seen LOW (pressed). It is read the moment
  // the press reaches the board, so even a quick click counts.
  const seePress = useCallback(async () => {
    if (lesson.id !== "button" || ok) return;
    const r = await gpioApi
      .call<{ state: BoardGpio }>(VIRTUAL_ID, { op: "state" })
      .catch(() => null);
    const st = r?.state?.pins.find((p) => p.pin === part.pin);
    if (st?.level === 0) {
      setOk(true);
      setMsg(t("lessons.button.seen"));
      onDone();
    }
  }, [lesson.id, ok, part.pin, onDone, t]);

  const check = async () => {
    const out = await gpioApi.virtualOutputs();
    if ((out[part.id] ?? 0) > 0) {
      setOk(true);
      onDone();
    }
  };

  // The helper answers {ok:false, error} rather than throwing: show that too.
  const send = async (request: GpioRequest) => {
    const r = await gpioApi.call(VIRTUAL_ID, request);
    if (!r.ok) throw new Error(td(`gpio.err.${r.error ?? "failed"}`, undefined, r.error ?? ""));
  };

  const act = async (what: string) => {
    setMsg(null);
    try {
      if (what === "on" || what === "off") {
        await send({ op: "output", pin: part.pin, value: what === "on" ? 1 : 0, timeout: 120 });
      } else if (what === "blink") {
        for (let i = 0; i < 6; i++) {
          await send({ op: "output", pin: part.pin, value: i % 2 ? 0 : 1, timeout: 120 });
          await sleep(300);
        }
      } else if (what.startsWith("servo")) {
        // PWM runs on an output: claim the pin LOW first, as the GPIO tab does.
        await send({ op: "output", pin: part.pin, value: 0, timeout: 120 });
        await send({ op: "pwm", pin: part.pin, freq: 50, duty: Number(what.slice(5)) });
      }
      await check();
    } catch (e) {
      setMsg(errorOf(e).message);
    }
  };

  return (
    <div>
      <p>{t(`lessons.${lesson.id}.virtual` as TKey)}</p>
      {lesson.id === "temp" ? null : <VirtualParts parts={lesson.parts} onPress={seePress} />}
      <div className="row">
        {lesson.id === "led" && (
          <>
            <button onClick={() => void act("on")}>{t("lessons.on")}</button>
            <button onClick={() => void act("off")}>{t("lessons.off")}</button>
            <button onClick={() => void act("blink")}>{t("lessons.blink")}</button>
          </>
        )}
        {lesson.id === "servo" && (
          <>
            <button onClick={() => void act("servo5")}>0°</button>
            <button onClick={() => void act("servo7.5")}>90°</button>
            <button onClick={() => void act("servo10")}>180°</button>
          </>
        )}
        {lesson.id === "temp" && <button onClick={onDone}>{t("lessons.next")}</button>}
      </div>
      {ok && <p className="notice">✓ {t("lessons.virtualOk")}</p>}
      {msg && <p className="muted">{msg}</p>}
    </div>
  );
}

/** Step 3: the generated code on a real board, after the wiring check. */
function RealRun({ lesson, session, code }: { lesson: Lesson; session: Session; code: string }) {
  const { t } = useT();
  const { run, stream, dialogs } = useBoardActions(session);
  const [log, setLog] = useState("");
  const [task, setTask] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const box = useRef<HTMLPreElement>(null);
  useEffect(() => {
    box.current?.scrollTo(0, box.current.scrollHeight);
  }, [log]);

  const go = async () => {
    setError(null);
    setLog("");
    try {
      if (lesson.id === "temp") {
        const v = await run<unknown>("sensors.read", {});
        setLog(JSON.stringify(v, null, 2));
        return;
      }
      const tk = await stream(
        "script.run",
        { code },
        (m) => {
          if (m.type === "text") setLog((l) => l + m.data + "\n");
          if (m.type === "end") {
            setTask(null);
            if (m.code !== 0 && m.code !== null) setError(m.error ?? `exit ${m.code}`);
          }
        },
        { title: t("lessons.runAsk", { board: session.info.title }), text: t("lessons.runText") },
      );
      setTask(tk);
    } catch (e) {
      setError(errorOf(e).message);
    }
  };

  return (
    <div>
      {dialogs}
      <div className="row">
        {task == null ? (
          <button className="primary" onClick={() => void go()}>
            {lesson.id === "temp"
              ? t("lessons.readSensor")
              : t("lessons.runOnBoard", { board: session.info.title })}
          </button>
        ) : (
          <button onClick={() => void boardApi.stop(session.info.id, task)}>
            {t("common.stop")}
          </button>
        )}
      </div>
      {error && <p className="error">{error}</p>}
      {log && (
        <pre ref={box} className="log-box">
          {log}
        </pre>
      )}
    </div>
  );
}

/** Beginner lessons: wire it, try it on the virtual board, then run it on yours. */
export function Lessons({ sessions, onClose }: { sessions: Session[]; onClose: () => void }) {
  const { t, td } = useT();
  useEscape(onClose);
  const [lesson, setLesson] = useState<Lesson | null>(null);
  const [step, setStep] = useState(0);
  const [advice, setAdvice] = useState<Advice[]>([]);
  const [code, setCode] = useState("");
  const [virtualDone, setVirtualDone] = useState(false);
  const [wired, setWired] = useState(false);
  const real = sessions.filter((s) => !s.isVirtual && s.state === "open");
  const [board, setBoard] = useState<number | null>(real[0]?.info.id ?? null);

  useEffect(() => {
    if (!lesson) return;
    gpioApi.wiring(lesson.parts).then(
      (r) => {
        setAdvice(r.advice);
        setCode(r.code);
      },
      () => {},
    );
  }, [lesson]);

  const pick = (l: Lesson) => {
    setLesson(l);
    setStep(0);
    setVirtualDone(false);
    setWired(false);
  };
  const doneVirtual = useCallback(() => setVirtualDone(true), []);
  const danger = advice.some((a) => a.level === "danger");
  const session = real.find((s) => s.info.id === board) ?? null;

  return (
    <div className="modal-backdrop">
      <div className="modal wide lessons">
        <div className="row">
          <h2 className="grow">
            {lesson ? t(`lessons.${lesson.id}.title` as TKey) : t("lessons.title")}
          </h2>
          {lesson && (
            <button className="ghost" onClick={() => setLesson(null)}>
              ← {t("lessons.all")}
            </button>
          )}
        </div>
        {!lesson && (
          <div className="apps-grid">
            {LESSONS.map((l) => (
              <button key={l.id} className="apps-card plugin" onClick={() => pick(l)}>
                <b>{t(`lessons.${l.id}.title` as TKey)}</b>
                <span className="muted small">{t(`lessons.${l.id}.about` as TKey)}</span>
              </button>
            ))}
          </div>
        )}
        {lesson && (
          <>
            <ol className="lesson-steps">
              {[t("lessons.step.wire"), t("lessons.step.virtual"), t("lessons.step.real")].map(
                (s, i) => (
                  <li key={s} className={i === step ? "on" : i < step ? "done" : ""}>
                    <button className="ghost" onClick={() => setStep(i)}>
                      {s}
                    </button>
                  </li>
                ),
              )}
            </ol>
            {step === 0 && (
              <div>
                <ol>
                  {lesson.wiring.map((k) => (
                    <li key={k}>{t(k)}</li>
                  ))}
                </ol>
                <p className="muted small">{t("lessons.safety")}</p>
                {advice.map((a, i) => (
                  <p key={i} className={a.level === "danger" ? "error" : "muted"}>
                    {a.level === "danger" ? "⛔" : a.level === "warn" ? "⚠" : "ℹ"}{" "}
                    {td(`wiring.${a.key}`, a.params, a.text)}
                  </p>
                ))}
                <button className="primary" onClick={() => setStep(1)}>
                  {t("lessons.next")}
                </button>
              </div>
            )}
            {step === 1 && (
              <div>
                <VirtualTry lesson={lesson} onDone={doneVirtual} />
                <button className="primary" disabled={!virtualDone} onClick={() => setStep(2)}>
                  {t("lessons.next")}
                </button>
              </div>
            )}
            {step === 2 && (
              <div>
                <p>{t(`lessons.${lesson.id}.real` as TKey)}</p>
                <pre className="log-box">{code}</pre>
                {danger ? (
                  <p className="error">{t("lessons.dangerStop")}</p>
                ) : real.length === 0 ? (
                  <p className="muted">{t("lessons.noBoard")}</p>
                ) : (
                  <>
                    <label>
                      {t("lessons.board")}{" "}
                      <select
                        value={board ?? ""}
                        onChange={(e) => setBoard(Number(e.target.value))}
                      >
                        {real.map((s) => (
                          <option key={s.info.id} value={s.info.id}>
                            {s.info.title}
                          </option>
                        ))}
                      </select>
                    </label>
                    <label className="check">
                      <input
                        type="checkbox"
                        checked={wired}
                        onChange={(e) => setWired(e.target.checked)}
                      />
                      {t("lessons.wiredConfirm")}
                    </label>
                    {session && wired && (
                      <RealRun
                        key={session.info.id}
                        lesson={lesson}
                        session={session}
                        code={code}
                      />
                    )}
                  </>
                )}
              </div>
            )}
          </>
        )}
        <div className="row end">
          <button onClick={onClose}>{t("common.close")}</button>
        </div>
      </div>
    </div>
  );
}
