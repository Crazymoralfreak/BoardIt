import { useCallback, useEffect, useState } from "react";
import { APP_IDS, queueFor, seriesName } from "../board/provisionQueue";
import {
  api,
  errorOf,
  formatBytes,
  type BoardSettings,
  type Bootfs,
  type Device,
  type DiskView,
  type OsImage,
  type PhaseProgress,
} from "../api";
import { useT, type TKey } from "../i18n";
import { ask } from "./dialogs";

type Mode = "flash" | "existing";
type Step = "source" | "settings" | "work" | "wait" | "done";

/** Image catalog tags: the Pi 500 and CM5 take Pi 5 images, the 400 and CM4 take Pi 4 ones. */
const BOARDS = [
  { id: "pi5-64bit", label: "Raspberry Pi 5 / 500 / CM5" },
  { id: "pi4-64bit", label: "Raspberry Pi 4 / 400 / CM4" },
  { id: "pi3-64bit", label: "Raspberry Pi 3 / Zero 2 W" },
  { id: "pi4-32bit", label: "Raspberry Pi 4 / 400 (32-bit)" },
  { id: "pi3-32bit", label: "Raspberry Pi 3 / Zero 2 W (32-bit)" },
];

const PHASE = {
  download: "wizard.phaseDownload",
  verify: "wizard.phaseVerify",
  write: "wizard.phaseWrite",
} as const;

/** Cold start (FR 3.3): card → first-boot config → wait for the board on the network. */
export function NewBoardWizard({
  onClose,
  onConnect,
}: {
  onClose: () => void;
  onConnect: (d: Device, user: string) => void;
}) {
  const { t } = useT();
  const [step, setStep] = useState<Step>("source");
  const [mode, setMode] = useState<Mode>("existing");
  const [board, setBoard] = useState(BOARDS[0].id);
  const [imagesList, setImages] = useState<OsImage[] | null>(null);
  const [image, setImage] = useState<OsImage | null>(null);
  const [disks, setDisks] = useState<DiskView[] | null>(null);
  const [disk, setDisk] = useState<DiskView | null>(null);
  const [bootfs, setBootfs] = useState<Bootfs[] | null>(null);
  const [target, setTarget] = useState<Bootfs | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState<PhaseProgress | null>(null);
  const [status, setStatus] = useState<string>("");
  const [found, setFound] = useState<Device | null>(null);
  const [series, setSeries] = useState(false);
  const [count, setCount] = useState(3);
  const [index, setIndex] = useState(1);
  const [apps, setApps] = useState<string[]>([]);

  const [publicKey, setPublicKey] = useState("");
  const [s, setS] = useState({
    hostname: "raspberrypi",
    username: "pi",
    password: "",
    ssid: "",
    wifiPassword: "",
    country: "RU",
    hidden: false,
    timezone: Intl.DateTimeFormat().resolvedOptions().timeZone ?? "",
    usbGadget: false,
  });
  const set = (k: keyof typeof s) => (e: React.ChangeEvent<HTMLInputElement>) =>
    setS({ ...s, [k]: e.target.type === "checkbox" ? e.target.checked : e.target.value });

  useEffect(() => {
    api
      .provisionDefaults()
      .then((d) => {
        setPublicKey(d.publicKey);
        setS((cur) => ({ ...cur, username: d.username || cur.username }));
      })
      .catch((e) => setError(errorOf(e).message));
  }, []);

  // Load what the chosen mode needs; state is only set from the promise callback.
  const loadSources = useCallback(async () => {
    if (mode === "existing") {
      const b = await api.bootfs();
      return () => {
        setBootfs(b);
        setTarget(b[0] ?? null);
      };
    }
    const [imgs, ds] = await Promise.all([api.images(board), api.disks()]);
    return () => {
      setImages(imgs);
      setImage((cur) => (cur && imgs.some((i) => i.url === cur.url) ? cur : (imgs[0] ?? null)));
      setDisks(ds);
      setDisk(ds.find((d) => !d.refusal) ?? null);
    };
  }, [mode, board]);

  const refreshSources = () => {
    setError(null);
    loadSources()
      .then((apply) => apply())
      .catch((e) => setError(errorOf(e).message));
  };

  useEffect(() => {
    loadSources()
      .then((apply) => apply())
      .catch((e) => setError(errorOf(e).message));
  }, [loadSources]);

  const name = series ? seriesName(s.hostname, index, count >= 100 ? 3 : 2) : s.hostname.trim();
  const settings = (): BoardSettings => ({
    hostname: name,
    username: s.username.trim(),
    password: s.password || null,
    ssh_keys: publicKey ? [publicKey] : [],
    ssh_password_auth: false,
    wifi: s.ssid
      ? { ssid: s.ssid, password: s.wifiPassword, hidden: s.hidden, country: s.country.trim() }
      : null,
    timezone: s.timezone || null,
    keymap: null,
    usb_gadget: s.usbGadget,
  });

  const findBootfs = async (): Promise<Bootfs | null> => {
    for (let i = 0; i < 30; i++) {
      const b = await api.bootfs();
      if (b[0]) return b[0];
      await new Promise((r) => setTimeout(r, 1000));
    }
    return null;
  };

  const start = async () => {
    setError(null);
    setStep("work");
    try {
      let dir = target;
      if (mode === "flash") {
        if (!image || !disk) throw new Error(t("wizard.noSelection"));
        setStatus(t("wizard.preparing"));
        const path = await api.downloadImage(image, setProgress);
        setStatus(t("wizard.writing"));
        await api.flash(disk.token, path, setProgress);
        setProgress(null);
        setStatus(t("wizard.findingBootfs"));
        dir = await findBootfs();
        if (!dir) throw new Error(t("wizard.bootfsMissing"));
      }
      if (!dir) throw new Error(t("wizard.noBootfsChosen"));
      setStatus(t("wizard.writingSettings"));
      await api.configure(dir.path, settings());
      await queueFor(name, apps);
      setStep("wait");
    } catch (e) {
      setError(errorOf(e).message);
      setStep("settings");
    } finally {
      setProgress(null);
    }
  };

  const wait = async () => {
    setError(null);
    setStatus(t("wizard.waiting"));
    try {
      const d = await api.waitForBoard(name, 300);
      if (d) {
        setFound(d);
        setStep("done");
      } else {
        setError(t("wizard.notFound"));
      }
    } catch (e) {
      setError(errorOf(e).message);
    } finally {
      setStatus("");
    }
  };

  const nextCard = () => {
    setIndex((i) => i + 1);
    setTarget(null);
    setDisk(null);
    setError(null);
    setStep("source");
    refreshSources();
  };

  const confirmFlash = async () => {
    if (!disk) return;
    const sure = await ask(
      t("wizard.eraseAsk", {
        name: disk.name,
        size: formatBytes(disk.size),
        where: disk.mounts.join(" ") || disk.device,
      }),
      { kind: "warning" },
    );
    if (sure) setStep("settings");
  };

  return (
    <div className="modal-backdrop">
      <div className="modal wide">
        <h2>{t("wizard.title")}</h2>

        {step === "source" && (
          <>
            <div className="seg">
              <button
                className={mode === "existing" ? "on" : ""}
                onClick={() => setMode("existing")}
              >
                {t("wizard.existing")}
              </button>
              <button className={mode === "flash" ? "on" : ""} onClick={() => setMode("flash")}>
                {t("wizard.flash")}
              </button>
            </div>
            {mode === "existing" ? (
              <>
                <p className="muted">{t("wizard.existingIntro")}</p>
                {bootfs?.length === 0 && <p className="notice warn">{t("wizard.noBootfs")}</p>}
                {bootfs?.map((b) => (
                  <label key={b.path} className="radio">
                    <input
                      type="radio"
                      checked={target?.path === b.path}
                      onChange={() => setTarget(b)}
                    />
                    {b.path} ·{" "}
                    {b.format === "cloud_init" ? "Trixie (cloud-init)" : "Bookworm (custom.toml)"}
                    {b.configured && t("wizard.configured")}
                  </label>
                ))}
                <div className="row end">
                  <button onClick={refreshSources}>{t("common.refresh")}</button>
                  <button
                    className="primary"
                    disabled={!target}
                    onClick={() => setStep("settings")}
                  >
                    {t("common.next")}
                  </button>
                </div>
              </>
            ) : (
              <>
                <p className="notice warn">{t("wizard.flashWarn")}</p>
                <label>
                  {t("wizard.boardModel")}
                  <select
                    value={board}
                    onChange={(e) => {
                      setImages(null);
                      setImage(null);
                      setBoard(e.target.value);
                    }}
                  >
                    {BOARDS.map((b) => (
                      <option key={b.id} value={b.id}>
                        {b.label}
                      </option>
                    ))}
                  </select>
                </label>
                <p className="muted small">{t("wizard.cmHint")}</p>
                <label>
                  {t("wizard.image")}
                  <select
                    value={image?.url ?? ""}
                    onChange={(e) =>
                      setImage(imagesList?.find((i) => i.url === e.target.value) ?? null)
                    }
                  >
                    {imagesList?.map((i) => (
                      <option key={i.url} value={i.url}>
                        {i.name} · {i.release_date} · {formatBytes(i.download_size)}
                      </option>
                    ))}
                  </select>
                </label>
                <div className="label">{t("wizard.card")}</div>
                {disks?.map((d) => (
                  <label key={d.token} className={`radio ${d.refusal ? "disabled" : ""}`}>
                    <input
                      type="radio"
                      disabled={!!d.refusal}
                      checked={disk?.token === d.token}
                      onChange={() => setDisk(d)}
                    />
                    {d.name || d.device} · {formatBytes(d.size)} · {d.bus} {d.mounts.join(" ")}
                    {d.refusal && (
                      <span className="muted">{t("wizard.refused", { reason: d.refusal })}</span>
                    )}
                  </label>
                ))}
                <div className="row end">
                  <button onClick={refreshSources}>{t("common.refresh")}</button>
                  <button
                    className="danger"
                    disabled={!disk || !image}
                    onClick={() => void confirmFlash()}
                  >
                    {t("common.next")}
                  </button>
                </div>
              </>
            )}
          </>
        )}

        {step === "settings" && (
          <>
            <div className="form">
              <label>
                {t("wizard.hostname")}
                <input value={s.hostname} onChange={set("hostname")} />
              </label>
              <label>
                {t("common.user")}
                <input value={s.username} onChange={set("username")} />
              </label>
              <label>
                {t("wizard.passwordOptional")}
                <input
                  type="password"
                  value={s.password}
                  onChange={set("password")}
                  placeholder={t("wizard.passwordHint")}
                />
              </label>
              <label>
                {t("wizard.timezone")}
                <input value={s.timezone} onChange={set("timezone")} />
              </label>
              <label className="check">
                <input
                  type="checkbox"
                  checked={series}
                  onChange={(e) => setSeries(e.target.checked)}
                />
                {t("wizard.series")}
              </label>
              {series && (
                <label>
                  {t("wizard.seriesCount")}
                  <input
                    type="number"
                    min={2}
                    max={200}
                    value={count}
                    onChange={(e) =>
                      setCount(Math.max(2, Math.min(200, Number(e.target.value) || 2)))
                    }
                  />
                  <span className="muted small">
                    {t("wizard.seriesNames", {
                      first: seriesName(s.hostname, 1, count >= 100 ? 3 : 2),
                      last: seriesName(s.hostname, count, count >= 100 ? 3 : 2),
                      now: name,
                    })}
                  </span>
                </label>
              )}
              <fieldset className="apps-pick">
                <legend>{t("wizard.firstApps")}</legend>
                {APP_IDS.map((a) => (
                  <label key={a} className="check">
                    <input
                      type="checkbox"
                      checked={apps.includes(a)}
                      onChange={(e) =>
                        setApps(e.target.checked ? [...apps, a] : apps.filter((x) => x !== a))
                      }
                    />
                    {a === "docker" ? "Docker" : t(`apps.${a}.name` as TKey)}
                  </label>
                ))}
                <p className="muted small">{t("wizard.firstAppsHint")}</p>
              </fieldset>
              <label className="check">
                <input type="checkbox" checked={s.usbGadget} onChange={set("usbGadget")} />
                {t("wizard.usbGadget")}
              </label>
              {s.usbGadget && <p className="muted small">{t("wizard.usbGadgetHint")}</p>}
              <label>
                {t("wizard.ssid")}
                <input value={s.ssid} onChange={set("ssid")} placeholder={t("wizard.ssidHint")} />
              </label>
              <label>
                {t("wizard.wifiPassword")}
                <input type="password" value={s.wifiPassword} onChange={set("wifiPassword")} />
              </label>
              <label>
                {t("wizard.country")}
                <input value={s.country} onChange={set("country")} maxLength={2} />
              </label>
              <label className="check">
                <input type="checkbox" checked={s.hidden} onChange={set("hidden")} />
                {t("wizard.hidden")}
              </label>
            </div>
            <p className="muted small">{t("wizard.settingsNote")}</p>
            {error && <p className="error">{error}</p>}
            <div className="row end">
              <button onClick={() => setStep("source")}>{t("common.back")}</button>
              <button className="primary" onClick={start}>
                {mode === "flash" ? t("wizard.flashAndConfigure") : t("wizard.configure")}
              </button>
            </div>
          </>
        )}

        {step === "work" && (
          <>
            <p>{status}</p>
            {progress && (
              <>
                <div className="muted">
                  {t("wizard.progress", {
                    phase:
                      progress.phase in PHASE
                        ? t(PHASE[progress.phase as keyof typeof PHASE])
                        : progress.phase,
                    done: formatBytes(progress.done),
                    total: formatBytes(progress.total),
                  })}
                </div>
                <div className="meter">
                  <div
                    className="meter-fill ok"
                    style={{
                      width: `${progress.total ? (progress.done / progress.total) * 100 : 0}%`,
                    }}
                  />
                </div>
              </>
            )}
            <div className="row end">
              <button onClick={() => api.cancelProvision()}>{t("wizard.cancel")}</button>
            </div>
          </>
        )}

        {step === "wait" && (
          <>
            <p>{t("wizard.ready")}</p>
            {series && (
              <p className="notice">
                {t("wizard.seriesDone", { i: index, n: count, name })}
                {index < count && (
                  <>
                    {" "}
                    <button className="primary" onClick={nextCard}>
                      {t("wizard.nextCard", {
                        name: seriesName(s.hostname, index + 1, count >= 100 ? 3 : 2),
                      })}
                    </button>
                  </>
                )}
              </p>
            )}
            {status && <p className="muted">{status}</p>}
            {error && <p className="error">{error}</p>}
            <div className="row end">
              {status ? (
                <button onClick={() => api.cancelProvision()}>{t("wizard.cancelWait")}</button>
              ) : (
                <button className="primary" onClick={wait}>
                  {t("wizard.startWait")}
                </button>
              )}
            </div>
          </>
        )}

        {step === "done" && found && (
          <>
            <p>
              {t("wizard.found", {
                name: found.hostname ?? "",
                addresses: found.addresses.join(", "),
              })}
            </p>
            <div className="row end">
              <button className="primary" onClick={() => onConnect(found, s.username)}>
                {t("common.connect")}
              </button>
            </div>
          </>
        )}

        <div className="row end">
          <button onClick={onClose}>{t("common.close")}</button>
        </div>
      </div>
    </div>
  );
}
