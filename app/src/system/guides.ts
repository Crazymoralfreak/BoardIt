/**
 * Mini-guides to the main processes. The texts live in i18n under `guides.<id>.*`:
 * `title`, `intro`, `step1…stepN` (what to do), `mind1…` (what to keep in mind),
 * `careful1…` (precautions, shown highlighted).
 */
export type GuideId = "deployPi" | "flashEsp" | "check" | "safety" | "connect";

export interface Guide {
  id: GuideId;
  steps: number;
  mind: number;
  careful: number;
  /** Other guides worth reading next. */
  see: GuideId[];
}

export const GUIDES: Guide[] = [
  { id: "safety", steps: 0, mind: 4, careful: 7, see: ["check"] },
  { id: "check", steps: 5, mind: 3, careful: 1, see: ["safety", "deployPi", "flashEsp"] },
  { id: "deployPi", steps: 6, mind: 4, careful: 2, see: ["check", "connect"] },
  { id: "flashEsp", steps: 6, mind: 4, careful: 3, see: ["connect", "safety"] },
  { id: "connect", steps: 5, mind: 3, careful: 1, see: ["deployPi", "flashEsp"] },
];

export const guide = (id: GuideId) => GUIDES.find((g) => g.id === id)!;

/** Every i18n key a guide uses. */
export function guideKeys(g: Guide): string[] {
  const k = (part: string, n: number) =>
    Array.from({ length: n }, (_, i) => `guides.${g.id}.${part}${i + 1}`);
  return [
    `guides.${g.id}.title`,
    `guides.${g.id}.intro`,
    ...k("step", g.steps),
    ...k("mind", g.mind),
    ...k("careful", g.careful),
  ];
}
