import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { api, errorOf, ACCENTS, type AppInfo, type Settings, type UpdateStatus } from "../api";
import { UpdateControls } from "./Updates";
import { SupportBundle } from "./SupportBundle";
import { useT } from "../i18n";
import { AgentsSection } from "../agents/Agents";
import { Row, Section, Select, Switch } from "../ui";

const SCALES = [70, 80, 90, 100, 110, 120, 130, 150, 175, 200];

/** Settings of the application, the same sections as in the other "It" apps. */
export function SettingsPage({
  info,
  settings,
  onChange,
  onWhatsNew,
  update,
}: {
  info: AppInfo | null;
  settings: Settings;
  onChange: (settings: Settings) => void;
  onWhatsNew: () => void;
  update: UpdateStatus;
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
        <Row label={t("settings.tmux")} hint={t("settings.tmuxHint")}>
          <Switch
            label={t("settings.tmux")}
            checked={settings.terminalTmux}
            onChange={(v) => set("terminalTmux", v)}
          />
        </Row>
        <Row label={t("settings.discoverAll")} hint={t("settings.discoverAllHint")}>
          <Switch
            label={t("settings.discoverAll")}
            checked={settings.discoverAllHosts}
            onChange={(v) => set("discoverAllHosts", v)}
          />
        </Row>
      </Section>

      <SupportSection />
      <GpioApiSection settings={settings} set={set} />
      <IntegrationsSection settings={settings} set={set} />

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
        <UpdateControls status={update} />
      </Section>

      <Section title={t("alerts.title")}>
        <Row label={t("alerts.enabled")}>
          <Switch
            label={t("alerts.enabled")}
            checked={settings.alerts.enabled}
            onChange={(v) => set("alerts", { ...settings.alerts, enabled: v })}
          />
        </Row>
        <Row label={t("alerts.temp", { value: settings.alerts.tempC })}>
          <input
            type="range"
            min={50}
            max={90}
            step={1}
            aria-label={t("alerts.temp", { value: settings.alerts.tempC })}
            disabled={!settings.alerts.enabled}
            value={settings.alerts.tempC}
            onChange={(e) => set("alerts", { ...settings.alerts, tempC: Number(e.target.value) })}
          />
        </Row>
        <Row label={t("alerts.underVoltage")}>
          <Switch
            label={t("alerts.underVoltage")}
            disabled={!settings.alerts.enabled}
            checked={settings.alerts.underVoltage}
            onChange={(v) => set("alerts", { ...settings.alerts, underVoltage: v })}
          />
        </Row>
        <Row label={t("alerts.offline")}>
          <Switch
            label={t("alerts.offline")}
            disabled={!settings.alerts.enabled}
            checked={settings.alerts.offline}
            onChange={(v) => set("alerts", { ...settings.alerts, offline: v })}
          />
        </Row>
      </Section>

      <AgentsSection value={settings.agents} onChange={(v) => set("agents", v)} />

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

function GpioApiSection({
  settings,
  set,
}: {
  settings: Settings;
  set: <K extends keyof Settings>(k: K, v: Settings[K]) => void;
}) {
  const { t } = useT();
  const [token, setToken] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (settings.gpioApi) invoke<string>("gpio_api_token").then(setToken, () => {});
  }, [settings.gpioApi]);
  return (
    <Section title={t("gpioApi.title")}>
      <Row label={t("gpioApi.enable")} hint={t("gpioApi.hint")}>
        <Switch
          label={t("gpioApi.enable")}
          checked={settings.gpioApi}
          onChange={(v) => set("gpioApi", v)}
        />
      </Row>
      {settings.gpioApi && (
        <>
          <Row label={t("gpioApi.port")}>
            <input
              type="number"
              min={1024}
              max={65535}
              defaultValue={settings.gpioApiPort}
              onBlur={(e) => {
                const v = Number(e.target.value);
                if (v >= 1024 && v <= 65535 && v !== settings.gpioApiPort) set("gpioApiPort", v);
              }}
            />
          </Row>
          <Row label={t("gpioApi.token")} hint={t("gpioApi.tokenHint")}>
            <code className="token">{token ? token.slice(0, 6) + "…" + token.slice(-4) : "…"}</code>
            <button
              disabled={!token}
              onClick={() =>
                token &&
                void writeText(token).then(() => {
                  setCopied(true);
                  setTimeout(() => setCopied(false), 1500);
                })
              }
            >
              {copied ? t("diag.copied") : t("gpioApi.copy")}
            </button>
          </Row>
        </>
      )}
    </Section>
  );
}

type Integr = Settings["integrations"];

function SecretField({ name, label, hint }: { name: string; label: string; hint?: string }) {
  const { t } = useT();
  const [has, setHas] = useState(false);
  const [value, setValue] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    invoke<boolean>("integrations_secret_has", { name }).then(setHas, () => {});
  }, [name]);
  const save = (v: string) => {
    setBusy(true);
    invoke("integrations_secret_set", { name, value: v })
      .then(() => {
        setHas(v.trim() !== "");
        setValue("");
      })
      .finally(() => setBusy(false));
  };
  return (
    <Row label={label} hint={hint}>
      <input
        type="password"
        autoComplete="off"
        placeholder={has ? t("integr.saved") : ""}
        value={value}
        onChange={(e) => setValue(e.target.value)}
      />
      <button disabled={busy || !value.trim()} onClick={() => save(value)}>
        {t("common.save")}
      </button>
      {has && (
        <button className="ghost" disabled={busy} onClick={() => save("")}>
          {t("integr.forget")}
        </button>
      )}
    </Row>
  );
}

function IntegrationsSection({
  settings,
  set,
}: {
  settings: Settings;
  set: <K extends keyof Settings>(k: K, v: Settings[K]) => void;
}) {
  const { t } = useT();
  const ig = settings.integrations;
  const [result, setResult] = useState<Record<string, string>>({});
  const put = (next: Partial<Integr["mqtt"]> | null, tg: Partial<Integr["telegram"]> | null) =>
    set("integrations", {
      mqtt: { ...ig.mqtt, ...(next ?? {}) },
      telegram: { ...ig.telegram, ...(tg ?? {}) },
    });
  const test = (kind: "mqtt" | "telegram") => {
    setResult((r) => ({ ...r, [kind]: "…" }));
    invoke<string>("integrations_test", { kind }).then(
      (ok) => setResult((r) => ({ ...r, [kind]: "✓ " + ok })),
      (e) => setResult((r) => ({ ...r, [kind]: "✗ " + errorOf(e).message })),
    );
  };
  const text = (value: string, onDone: (v: string) => void, placeholder?: string) => (
    <input
      key={value}
      defaultValue={value}
      placeholder={placeholder}
      onBlur={(e) => e.target.value.trim() !== value && onDone(e.target.value.trim())}
    />
  );
  return (
    <Section title={t("integr.title")}>
      <Row label={t("integr.mqtt")} hint={t("integr.mqttHint")}>
        <Switch
          label={t("integr.mqtt")}
          checked={ig.mqtt.enabled}
          onChange={(v) => put({ enabled: v }, null)}
        />
      </Row>
      {ig.mqtt.enabled && (
        <>
          <Row label={t("integr.broker")}>
            {text(ig.mqtt.host, (v) => put({ host: v }, null), "192.168.1.10")}
            <input
              type="number"
              className="narrow"
              min={1}
              max={65535}
              defaultValue={ig.mqtt.port}
              onBlur={(e) => {
                const v = Number(e.target.value);
                if (v > 0 && v < 65536 && v !== ig.mqtt.port) put({ port: v }, null);
              }}
              aria-label={t("gpioApi.port")}
            />
          </Row>
          <Row label={t("integr.user")}>{text(ig.mqtt.user, (v) => put({ user: v }, null))}</Row>
          <SecretField name="mqtt-password" label={t("integr.password")} />
          <Row label={t("integr.prefix")} hint={t("integr.prefixHint", { prefix: ig.mqtt.prefix })}>
            {text(ig.mqtt.prefix, (v) => put({ prefix: v }, null))}
          </Row>
          <Row label={t("integr.discovery")} hint={t("integr.discoveryHint")}>
            <Switch
              label={t("integr.discovery")}
              checked={ig.mqtt.discovery}
              onChange={(v) => put({ discovery: v }, null)}
            />
          </Row>
          <Row label="">
            <button disabled={!ig.mqtt.host} onClick={() => test("mqtt")}>
              {t("integr.test")}
            </button>
            {result.mqtt && <span className="muted">{result.mqtt}</span>}
          </Row>
        </>
      )}
      <Row label={t("integr.telegram")} hint={t("integr.telegramHint")}>
        <Switch
          label={t("integr.telegram")}
          checked={ig.telegram.enabled}
          onChange={(v) => put(null, { enabled: v })}
        />
      </Row>
      {ig.telegram.enabled && (
        <>
          <SecretField
            name="telegram-bot-token"
            label={t("integr.botToken")}
            hint={t("integr.botTokenHint")}
          />
          <Row label={t("integr.chatId")} hint={t("integr.chatIdHint")}>
            {text(ig.telegram.chatId, (v) => put(null, { chatId: v }))}
          </Row>
          <Row label={t("integr.tgAlerts")}>
            <Switch
              label={t("integr.tgAlerts")}
              checked={ig.telegram.alerts}
              onChange={(v) => put(null, { alerts: v })}
            />
          </Row>
          <Row label={t("integr.tgReboot")} hint={t("integr.tgRebootHint")}>
            <Switch
              label={t("integr.tgReboot")}
              checked={ig.telegram.allowReboot}
              onChange={(v) => put(null, { allowReboot: v })}
            />
          </Row>
          <Row label="">
            <button onClick={() => test("telegram")}>{t("integr.test")}</button>
            {result.telegram && <span className="muted">{result.telegram}</span>}
          </Row>
        </>
      )}
    </Section>
  );
}

function SupportSection() {
  const { t } = useT();
  const [open, setOpen] = useState(false);
  return (
    <Section title={t("support.section")}>
      <Row label={t("support.make")} hint={t("support.hint")}>
        <button onClick={() => setOpen(true)}>{t("support.makeButton")}</button>
      </Row>
      {open && <SupportBundle onClose={() => setOpen(false)} />}
    </Section>
  );
}
