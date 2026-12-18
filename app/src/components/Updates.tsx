import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, formatBytes, type Settings, type UpdateStatus } from "../api";
import { useT } from "../i18n";

const IDLE: UpdateStatus = {
  state: "idle",
  version: null,
  notes: null,
  downloaded: 0,
  total: 0,
  portable: true,
  error: null,
};

/** The update status, kept current by `update:status` events. */
export function useUpdates(): UpdateStatus {
  const [status, setStatus] = useState<UpdateStatus>(IDLE);
  useEffect(() => {
    void api.updateStatus().then(setStatus);
    const un = listen<UpdateStatus>("update:status", (e) => setStatus(e.payload));
    return () => void un.then((f) => f());
  }, []);
  return status;
}

/** One line for the settings page. */
export function useUpdateText(status: UpdateStatus): string {
  const { t } = useT();
  const version = status.version ?? "";
  switch (status.state) {
    case "idle":
      return t("update.idle");
    case "checking":
      return t("update.checking");
    case "upToDate":
      return t("update.upToDate");
    case "available":
      return t("update.available", { version });
    case "downloading":
      return t("update.downloading", {
        version,
        progress: status.total
          ? `${Math.round((status.downloaded / status.total) * 100)}%`
          : formatBytes(status.downloaded),
      });
    case "installing":
      return t("update.installing", { version });
    case "failed":
      return t("update.failed");
  }
}

/** Offers a found version once; "skip" remembers it so it is not offered again. */
export function UpdateBanner({ status, settings }: { status: UpdateStatus; settings: Settings }) {
  const { t } = useT();
  const [later, setLater] = useState<string | null>(null);
  const version = status.version;
  if (status.state !== "available" || !version) return null;
  if (later === version || settings.skippedVersion === version) return null;
  return (
    <div className="banner info">
      <span>
        {t("update.banner", { version })}
        {status.portable && <span className="muted"> {t("update.portable")}</span>}
      </span>
      <span>
        {!status.portable && (
          <button className="primary" onClick={() => void api.updateInstall()}>
            {t("update.install")}
          </button>
        )}
        <button onClick={() => setLater(version)}>{t("update.later")}</button>
        <button className="ghost" onClick={() => void api.updateSkip(version)}>
          {t("update.skip")}
        </button>
      </span>
    </div>
  );
}

/** Rows for the "Updates" section of the settings page. */
export function UpdateControls({ status }: { status: UpdateStatus }) {
  const { t } = useT();
  const text = useUpdateText(status);
  const busy = ["checking", "downloading", "installing"].includes(status.state);
  return (
    <div className="ui-row">
      <div className="ui-row-label">
        {t("settings.updateStatus")}
        <div className="muted small" title={status.error ?? undefined}>
          {text}
        </div>
      </div>
      <div className="ui-row-control">
        {status.state === "available" && !status.portable && (
          <button className="primary" onClick={() => void api.updateInstall()}>
            {t("update.install")}
          </button>
        )}
        <button disabled={busy} onClick={() => void api.updateCheck()}>
          {t("update.checkNow")}
        </button>
      </div>
    </div>
  );
}
