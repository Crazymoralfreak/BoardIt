import { useEffect, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api, errorOf, type Profile, type Telemetry } from "../api";
import { useT } from "../i18n";
import type { ViewProps } from "../views";
import { wiringDoc, type Part } from "../gpio/api";
import { loadSnippets, type Snippet } from "./snippets";

/** What BoardIt keeps about a board besides its profile. */
interface Passport {
  notes: string;
  photos: { id: string; name: string; dataUrl: string }[];
  facts?: Record<string, string>;
}

export const passportDoc = (profileId: string) =>
  "passport-" +
  profileId
    .toLowerCase()
    .replace(/[^a-z0-9-]/g, "-")
    .slice(0, 52);

/** Shared board file: no password, key, address history or host key. */
export interface BoardExport {
  boardit: 1;
  name: string;
  host: string;
  port: number;
  user: string;
  mac: string | null;
  passport: Passport;
  wiring: Part[];
  snippets: Omit<Snippet, "id" | "profileId">[];
}

/** Shrink a photo to at most 1280 px on the long side, as JPEG. */
async function shrink(bytes: Uint8Array, mime: string): Promise<string> {
  const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type: mime }));
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const i = new Image();
      i.onload = () => resolve(i);
      i.onerror = reject;
      i.src = url;
    });
    const k = Math.min(1, 1280 / Math.max(img.width, img.height));
    const c = document.createElement("canvas");
    c.width = Math.round(img.width * k);
    c.height = Math.round(img.height * k);
    c.getContext("2d")!.drawImage(img, 0, 0, c.width, c.height);
    return c.toDataURL("image/jpeg", 0.82);
  } finally {
    URL.revokeObjectURL(url);
  }
}

/** Board passport: notes, photos, facts and wiring; print to PDF, share without secrets. */
export function PassportView({ session }: ViewProps) {
  const { t } = useT();
  const profileId = session.info.profileId;
  const [doc, setDoc] = useState<Passport | null>(null);
  const [wiring, setWiring] = useState<Part[]>([]);
  const [facts, setFacts] = useState<Telemetry | null>(null);
  const [profile, setProfile] = useState<Profile | null>(null);
  const [note, setNote] = useState<string | null>(null);

  useEffect(() => {
    api.docGet<Passport>(passportDoc(profileId)).then(
      (d) =>
        setDoc(
          d && typeof d.notes === "string"
            ? { ...d, photos: d.photos ?? [] }
            : { notes: "", photos: [] },
        ),
      () => setDoc({ notes: "", photos: [] }),
    );
    api.docGet<Part[]>(wiringDoc(profileId)).then(
      (p) => setWiring(Array.isArray(p) ? p : []),
      () => {},
    );
    api.profiles().then(
      (ps) => setProfile(ps.find((p) => p.id === profileId) ?? null),
      () => {},
    );
    api.telemetry(session.info.id).then(setFacts, () => {});
  }, [profileId, session]);

  const update = (next: Passport) => {
    setDoc(next);
    void api.docSet(passportDoc(profileId), next).catch((e) => setNote(errorOf(e).message));
  };

  const addPhotos = async () => {
    if (!doc) return;
    const picked = await open({
      multiple: true,
      filters: [{ name: t("passport.images"), extensions: ["jpg", "jpeg", "png", "webp"] }],
    });
    if (!picked) return;
    const photos = [...doc.photos];
    for (const p of Array.isArray(picked) ? picked : [picked]) {
      try {
        const bytes = await api.localRead(p);
        const ext = p.split(".").pop()?.toLowerCase() ?? "jpeg";
        photos.push({
          id: crypto.randomUUID(),
          name: p.split(/[\\/]/).pop() ?? p,
          dataUrl: await shrink(
            bytes,
            ext === "png" ? "image/png" : ext === "webp" ? "image/webp" : "image/jpeg",
          ),
        });
      } catch (e) {
        setNote(errorOf(e).message);
      }
    }
    update({ ...doc, photos });
  };

  const exportBoard = async () => {
    if (!doc || !profile) return;
    const snippets = (await loadSnippets())
      .filter((s) => s.profileId === profileId)
      .map(({ name, command }) => ({ name, command }));
    const data: BoardExport = {
      boardit: 1,
      name: profile.name,
      host: profile.host,
      port: profile.port,
      user: profile.user,
      mac: profile.mac,
      passport: { notes: doc.notes, photos: doc.photos },
      wiring,
      snippets,
    };
    const path = await save({
      defaultPath: `${profile.name}.boardit.json`,
      filters: [{ name: "BoardIt", extensions: ["json"] }],
    });
    if (!path) return;
    await api.localWrite(path, new TextEncoder().encode(JSON.stringify(data, null, 2)));
    setNote(t("passport.exported", { path }));
  };

  if (!doc) return <div className="board-view muted">{t("common.loading")}</div>;
  const gb = (kb: number | null) => (kb ? `${(kb / 1048576).toFixed(1)} GB` : "—");
  const factRows: [string, string][] = [
    [t("passport.model"), facts?.model ?? "—"],
    [t("passport.os"), facts?.os ?? "—"],
    [t("passport.kernel"), facts?.kernel ?? "—"],
    [t("passport.hostname"), facts?.hostname ?? "—"],
    [t("passport.memory"), gb(facts?.mem_total_kb ?? null)],
    [t("passport.disk"), gb(facts?.disk_total_kb ?? null)],
    [t("passport.login"), profile ? `${profile.user}@${profile.host}:${profile.port}` : "—"],
    ["MAC", profile?.mac ?? "—"],
  ];

  return (
    <div className="board-view board-scroll passport">
      <div className="row no-print">
        <button onClick={() => window.print()}>{t("passport.pdf")}</button>
        <button onClick={() => void exportBoard()} disabled={!profile}>
          {t("passport.export")}
        </button>
        {note && <span className="muted small">{note}</span>}
      </div>
      <p className="muted small no-print">{t("passport.hint")}</p>

      <article className="passport-page">
        <h2>{session.info.title}</h2>
        <table className="board-table">
          <tbody>
            {factRows.map(([k, v]) => (
              <tr key={k}>
                <th>{k}</th>
                <td>{v}</td>
              </tr>
            ))}
          </tbody>
        </table>

        <h3>{t("passport.notes")}</h3>
        <textarea
          className="passport-notes no-print"
          rows={8}
          value={doc.notes}
          placeholder={t("passport.notesHint")}
          onChange={(e) => setDoc({ ...doc, notes: e.target.value })}
          onBlur={() => update(doc)}
        />
        <div className="print-only passport-notes-print">{doc.notes || "—"}</div>

        <h3>{t("passport.wiring")}</h3>
        {wiring.length === 0 ? (
          <p className="muted">{t("passport.noWiring")}</p>
        ) : (
          <table className="board-table">
            <thead>
              <tr>
                <th>{t("passport.part")}</th>
                <th>{t("passport.pin")}</th>
              </tr>
            </thead>
            <tbody>
              {wiring.map((p) => (
                <tr key={p.id}>
                  <td>{p.name || p.kind}</td>
                  <td>GPIO{p.pin}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}

        <h3>{t("passport.photos")}</h3>
        <div className="passport-photos">
          {doc.photos.map((ph) => (
            <figure key={ph.id}>
              <img src={ph.dataUrl} alt={ph.name} />
              <figcaption>
                {ph.name}
                <button
                  className="ghost no-print"
                  aria-label={t("common.delete")}
                  onClick={() =>
                    update({ ...doc, photos: doc.photos.filter((x) => x.id !== ph.id) })
                  }
                >
                  ✕
                </button>
              </figcaption>
            </figure>
          ))}
        </div>
        <button className="no-print" onClick={() => void addPhotos()}>
          {t("passport.addPhoto")}
        </button>
      </article>
    </div>
  );
}

/** Read a file from `exportBoard` and save it as a new board with its notes and wiring. */
export async function importBoard(path: string): Promise<Profile> {
  const text = new TextDecoder().decode(await api.localRead(path));
  const d = JSON.parse(text) as BoardExport;
  if (d.boardit !== 1 || typeof d.host !== "string" || !d.host)
    throw new Error("not a BoardIt board file");
  const id = `import-${crypto.randomUUID().slice(0, 8)}`;
  const profile: Profile = {
    id,
    name: String(d.name || d.host).slice(0, 64),
    host: d.host,
    port: Number(d.port) || 22,
    user: String(d.user || "pi"),
    identity_files: [],
    host_key_alias: null,
    ssh_alias: null,
    source: "manual",
    mac: d.mac ?? null,
    last_address: null,
    last_connected_ms: null,
  };
  await api.saveProfile(profile);
  if (d.passport)
    await api.docSet(passportDoc(id), {
      notes: String(d.passport.notes ?? ""),
      photos: d.passport.photos ?? [],
    });
  if (Array.isArray(d.wiring)) await api.docSet(wiringDoc(id), d.wiring);
  if (Array.isArray(d.snippets) && d.snippets.length) {
    const { loadSnippets: load, saveSnippets } = await import("./snippets");
    const all = await load();
    await saveSnippets([
      ...all,
      ...d.snippets.map((s) => ({
        id: crypto.randomUUID(),
        name: String(s.name),
        command: String(s.command),
        profileId: id,
      })),
    ]);
  }
  return profile;
}
