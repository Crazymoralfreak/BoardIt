import { useCallback, useEffect, useState } from "react";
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

type Mode = "flash" | "existing";
type Step = "source" | "settings" | "work" | "wait" | "done";

const BOARDS = [
  { id: "pi5-64bit", label: "Raspberry Pi 5" },
  { id: "pi4-64bit", label: "Raspberry Pi 4 / 400" },
  { id: "pi3-64bit", label: "Raspberry Pi 3 / Zero 2 W" },
];

const PHASE = {
  download: "Скачивание образа",
  verify: "Проверка",
  write: "Запись на карту",
} as const;

/** Cold start (FR 3.3): card → first-boot config → wait for the board on the network. */
export function NewBoardWizard({
  onClose,
  onConnect,
}: {
  onClose: () => void;
  onConnect: (d: Device, user: string) => void;
}) {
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

  const settings = (): BoardSettings => ({
    hostname: s.hostname.trim(),
    username: s.username.trim(),
    password: s.password || null,
    ssh_keys: publicKey ? [publicKey] : [],
    ssh_password_auth: false,
    wifi: s.ssid
      ? { ssid: s.ssid, password: s.wifiPassword, hidden: s.hidden, country: s.country.trim() }
      : null,
    timezone: s.timezone || null,
    keymap: null,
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
        if (!image || !disk) throw new Error("не выбран образ или карта");
        setStatus("Подготовка образа");
        const path = await api.downloadImage(image, setProgress);
        setStatus("Запись");
        await api.flash(disk.token, path, setProgress);
        setProgress(null);
        setStatus("Ищу загрузочный раздел карты");
        dir = await findBootfs();
        if (!dir)
          throw new Error(
            "Windows не подключила раздел bootfs. Выньте и снова вставьте карту, затем выберите «Карта уже записана».",
          );
      }
      if (!dir) throw new Error("не выбран загрузочный раздел");
      setStatus("Записываю настройки первой загрузки");
      await api.configure(dir.path, settings());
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
    setStatus("Жду, пока плата загрузится и подключится к сети (до 5 минут)…");
    try {
      const d = await api.waitForBoard(s.hostname, 300);
      if (d) {
        setFound(d);
        setStep("done");
      } else {
        setError(
          "Плата не появилась за 5 минут. Проверьте питание и Wi-Fi, затем запустите «Не вижу плату».",
        );
      }
    } catch (e) {
      setError(errorOf(e).message);
    } finally {
      setStatus("");
    }
  };

  const confirmFlash = () => {
    if (!disk) return;
    const sure = window.confirm(
      `Все данные на «${disk.name}» (${formatBytes(disk.size)}, ${disk.mounts.join(" ") || disk.device}) будут уничтожены. Продолжить?`,
    );
    if (sure) setStep("settings");
  };

  return (
    <div className="modal-backdrop">
      <div className="modal wide">
        <h2>Новая плата</h2>

        {step === "source" && (
          <>
            <div className="seg">
              <button
                className={mode === "existing" ? "on" : ""}
                onClick={() => setMode("existing")}
              >
                Карта уже записана
              </button>
              <button className={mode === "flash" ? "on" : ""} onClick={() => setMode("flash")}>
                Записать образ (эксп.)
              </button>
            </div>
            {mode === "existing" ? (
              <>
                <p className="muted">
                  Запишите Raspberry Pi OS на карту (например, Raspberry Pi Imager без настроек),
                  вставьте её в компьютер. BoardIt допишет настройки: имя, пользователя, Wi-Fi, SSH
                  и ваш ключ.
                </p>
                {bootfs?.length === 0 && (
                  <p className="notice warn">Загрузочный раздел карты не найден.</p>
                )}
                {bootfs?.map((b) => (
                  <label key={b.path} className="radio">
                    <input
                      type="radio"
                      checked={target?.path === b.path}
                      onChange={() => setTarget(b)}
                    />
                    {b.path} ·{" "}
                    {b.format === "cloud_init" ? "Trixie (cloud-init)" : "Bookworm (custom.toml)"}
                    {b.configured && " · уже настроена, настройки будут заменены"}
                  </label>
                ))}
                <div className="row end">
                  <button onClick={refreshSources}>Обновить</button>
                  <button
                    className="primary"
                    disabled={!target}
                    onClick={() => setStep("settings")}
                  >
                    Далее
                  </button>
                </div>
              </>
            ) : (
              <>
                <p className="notice warn">
                  Запись образа нужна с правами администратора и ещё не проверялась на реальных
                  картах.
                </p>
                <label>
                  Плата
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
                <label>
                  Образ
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
                <div className="label">Карта</div>
                {disks?.map((d) => (
                  <label key={d.token} className={`radio ${d.refusal ? "disabled" : ""}`}>
                    <input
                      type="radio"
                      disabled={!!d.refusal}
                      checked={disk?.token === d.token}
                      onChange={() => setDisk(d)}
                    />
                    {d.name || d.device} · {formatBytes(d.size)} · {d.bus} {d.mounts.join(" ")}
                    {d.refusal && <span className="muted"> — нельзя: {d.refusal}</span>}
                  </label>
                ))}
                <div className="row end">
                  <button onClick={refreshSources}>Обновить</button>
                  <button className="danger" disabled={!disk || !image} onClick={confirmFlash}>
                    Далее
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
                Имя платы
                <input value={s.hostname} onChange={set("hostname")} />
              </label>
              <label>
                Пользователь
                <input value={s.username} onChange={set("username")} />
              </label>
              <label>
                Пароль (необязательно)
                <input
                  type="password"
                  value={s.password}
                  onChange={set("password")}
                  placeholder="вход только по ключу"
                />
              </label>
              <label>
                Часовой пояс
                <input value={s.timezone} onChange={set("timezone")} />
              </label>
              <label>
                Wi-Fi (SSID)
                <input value={s.ssid} onChange={set("ssid")} placeholder="пусто — только кабель" />
              </label>
              <label>
                Пароль Wi-Fi
                <input type="password" value={s.wifiPassword} onChange={set("wifiPassword")} />
              </label>
              <label>
                Страна Wi-Fi
                <input value={s.country} onChange={set("country")} maxLength={2} />
              </label>
              <label className="check">
                <input type="checkbox" checked={s.hidden} onChange={set("hidden")} />
                скрытая сеть
              </label>
            </div>
            <p className="muted small">
              SSH включится, вход по паролю через SSH будет выключен. На плату попадёт ключ BoardIt;
              пароли сохраняются только в виде хэшей.
            </p>
            {error && <p className="error">{error}</p>}
            <div className="row end">
              <button onClick={() => setStep("source")}>Назад</button>
              <button className="primary" onClick={start}>
                {mode === "flash" ? "Записать и настроить" : "Записать настройки"}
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
                  {PHASE[progress.phase as keyof typeof PHASE] ?? progress.phase}:{" "}
                  {formatBytes(progress.done)} из {formatBytes(progress.total)}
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
              <button onClick={() => api.cancelProvision()}>Отменить</button>
            </div>
          </>
        )}

        {step === "wait" && (
          <>
            <p>
              Готово. Извлеките карту, вставьте её в плату и включите питание. Первая загрузка
              занимает 1–3 минуты.
            </p>
            {status && <p className="muted">{status}</p>}
            {error && <p className="error">{error}</p>}
            <div className="row end">
              {status ? (
                <button onClick={() => api.cancelProvision()}>Отменить ожидание</button>
              ) : (
                <button className="primary" onClick={wait}>
                  Плата включена — ждать
                </button>
              )}
            </div>
          </>
        )}

        {step === "done" && found && (
          <>
            <p>
              Плата <b>{found.hostname}</b> в сети: {found.addresses.join(", ")}.
            </p>
            <div className="row end">
              <button className="primary" onClick={() => onConnect(found, s.username)}>
                Подключиться
              </button>
            </div>
          </>
        )}

        <div className="row end">
          <button onClick={onClose}>Закрыть</button>
        </div>
      </div>
    </div>
  );
}
