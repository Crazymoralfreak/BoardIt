import { api, ACCENTS, type AppInfo, type Settings } from "../api";
import { useT } from "../i18n";
import { Row, Section, Select, Switch } from "../ui";

const SCALES = [70, 80, 90, 100, 110, 120, 130, 150, 175, 200];

/** Settings of the application, the same sections as in the other "It" apps. */
export function SettingsPage({
  info,
  settings,
  onChange,
  onWhatsNew,
}: {
  info: AppInfo | null;
  settings: Settings;
  onChange: (settings: Settings) => void;
  onWhatsNew: () => void;
}) {
  const { t, td } = useT();
  const set = <K extends keyof Settings>(key: K, value: Settings[K]) =>
    onChange({ ...settings, [key]: value });

  return (
    <div className="page">
      <h1>{t("settings.title")}</h1>

      <Section title={t("settings.interface")}>
        <Row label={t("settings.language")}>
          <Select
            value={settings.language}
            onChange={(v) => set("language", v)}
            options={[
              { value: "", label: t("settings.languageSystem") },
              { value: "ru", label: "Русский" },
              { value: "en", label: "English" },
            ]}
          />
        </Row>
        <Row label={t("settings.theme")}>
          <Select
            value={settings.theme}
            onChange={(v) => set("theme", v)}
            options={[
              { value: "system", label: t("settings.themeSystem") },
              { value: "light", label: t("settings.themeLight") },
              { value: "dark", label: t("settings.themeDark") },
            ]}
          />
        </Row>
        <Row label={t("settings.accent")}>
          <div className="swatches">
            {ACCENTS.map((a) => (
              <button
                key={a}
                className={`swatch ${settings.accent === a ? "on" : ""}`}
                data-swatch={a}
                title={td(`settings.accents.${a}`)}
                aria-label={td(`settings.accents.${a}`)}
                onClick={() => set("accent", a)}
              />
            ))}
          </div>
        </Row>
        <Row label={t("settings.scale")} hint={t("settings.scaleHint")}>
          <Select
            value={String(settings.uiScale)}
            onChange={(v) => set("uiScale", Number(v))}
            options={[...new Set([...SCALES, settings.uiScale])]
              .sort((a, b) => a - b)
              .map((s) => ({ value: String(s), label: `${s}%` }))}
          />
        </Row>
      </Section>

      <Section title={t("settings.system")}>
        <Row label={t("settings.autostart")}>
          <Switch
            label={t("settings.autostart")}
            checked={settings.autostart}
            onChange={(v) => set("autostart", v)}
          />
        </Row>
        <Row label={t("settings.startMinimized")}>
          <Switch
            label={t("settings.startMinimized")}
            checked={settings.startMinimized}
            onChange={(v) => set("startMinimized", v)}
          />
        </Row>
        <Row label={t("settings.closeToTray")}>
          <Switch
            label={t("settings.closeToTray")}
            checked={settings.closeToTray}
            onChange={(v) => set("closeToTray", v)}
          />
        </Row>
      </Section>

      <Section title={t("settings.updates")}>
        <Row label={t("settings.checkUpdates")}>
          <Switch
            label={t("settings.checkUpdates")}
            checked={settings.checkUpdates}
            onChange={(v) => set("checkUpdates", v)}
          />
        </Row>
        <Row label={t("settings.channel")}>
          <Select
            value={settings.updateChannel}
            onChange={(v) => set("updateChannel", v)}
            options={[
              { value: "stable", label: t("settings.channelStable") },
              { value: "beta", label: t("settings.channelBeta") },
            ]}
          />
        </Row>
      </Section>

      <Section title={t("settings.data")}>
        <div className="row">
          <button onClick={() => void api.revealData()}>{t("settings.openData")}</button>
          <button onClick={() => void api.revealLogs()}>{t("settings.openLogs")}</button>
        </div>
      </Section>

      <Section title={t("settings.about")}>
        <p>
          <b>BoardIt</b> · {info && t("settings.version", { version: info.version })}
        </p>
        <p className="muted">{t("settings.license")}</p>
        <button onClick={onWhatsNew}>{t("settings.whatsNew")}</button>
      </Section>
    </div>
  );
}
