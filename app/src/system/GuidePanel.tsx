import { useT } from "../i18n";
import { GUIDES, guide, type GuideId } from "./guides";

/** A small "?" next to an action: opens its guide in the side panel. */
export function GuideButton({ id, onOpen }: { id: GuideId; onOpen: (id: GuideId) => void }) {
  const { t } = useT();
  return (
    <button
      type="button"
      className="guide-btn"
      title={t(`guides.${id}.title`)}
      aria-label={t("guides.open", { title: t(`guides.${id}.title`) })}
      onClick={() => onOpen(id)}
    >
      ?
    </button>
  );
}

/** The guide beside the work, so it stays open while the user follows it. */
export function GuidePanel({
  id,
  onOpen,
  onClose,
}: {
  id: GuideId;
  onOpen: (id: GuideId) => void;
  onClose: () => void;
}) {
  const { t, td } = useT();
  const g = guide(id);
  const list = (part: string, n: number) =>
    Array.from({ length: n }, (_, i) => td(`guides.${id}.${part}${i + 1}`));
  return (
    <aside className="guide-panel" aria-label={t(`guides.${id}.title`)}>
      <div className="row">
        <h3>{t(`guides.${id}.title`)}</h3>
        <button className="link" onClick={onClose} aria-label={t("common.close")}>
          ✕
        </button>
      </div>
      <p>{t(`guides.${id}.intro`)}</p>
      {g.steps > 0 && (
        <>
          <h4>{t("guides.steps")}</h4>
          <ol>
            {list("step", g.steps).map((s, i) => (
              <li key={i}>{s}</li>
            ))}
          </ol>
        </>
      )}
      {g.mind > 0 && (
        <>
          <h4>{t("guides.mind")}</h4>
          <ul>
            {list("mind", g.mind).map((s, i) => (
              <li key={i}>{s}</li>
            ))}
          </ul>
        </>
      )}
      {g.careful > 0 && (
        <div className="guide-careful">
          <h4>⚠ {t("guides.careful")}</h4>
          <ul>
            {list("careful", g.careful).map((s, i) => (
              <li key={i}>{s}</li>
            ))}
          </ul>
        </div>
      )}
      {g.see.length > 0 && (
        <p className="small">
          {t("guides.see")}{" "}
          {g.see.map((s) => (
            <button key={s} className="link" onClick={() => onOpen(s)}>
              {t(`guides.${s}.title`)}
            </button>
          ))}
        </p>
      )}
    </aside>
  );
}

/** The list of all guides (in the Lessons tab and the command palette). */
export function GuideList({ onOpen }: { onOpen: (id: GuideId) => void }) {
  const { t } = useT();
  return (
    <ul className="guide-list">
      {GUIDES.map((g) => (
        <li key={g.id}>
          <button className="link" onClick={() => onOpen(g.id)}>
            {t(`guides.${g.id}.title`)}
          </button>
          <span className="muted small"> — {t(`guides.${g.id}.intro`)}</span>
        </li>
      ))}
    </ul>
  );
}
