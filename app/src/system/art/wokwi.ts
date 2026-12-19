/**
 * Wokwi parts (MIT, © Uri Shaked) drawn into the canvas: each element renders once off screen,
 * its SVG is copied out with its CSS written onto the shapes and its ids made unique, so the
 * canvas stays one plain SVG (it exports as is).
 */
import { useEffect, useState } from "react";
import "@wokwi/elements/dist/esm/arduino-uno-element.js";
import "@wokwi/elements/dist/esm/buzzer-element.js";
import "@wokwi/elements/dist/esm/dht22-element.js";
import "@wokwi/elements/dist/esm/gas-sensor-element.js";
import "@wokwi/elements/dist/esm/hc-sr04-element.js";
import "@wokwi/elements/dist/esm/hx711-element.js";
import "@wokwi/elements/dist/esm/lcd1602-element.js";
import "@wokwi/elements/dist/esm/lcd2004-element.js";
import "@wokwi/elements/dist/esm/led-element.js";
import "@wokwi/elements/dist/esm/photoresistor-sensor-element.js";
import "@wokwi/elements/dist/esm/pir-motion-sensor-element.js";
import "@wokwi/elements/dist/esm/potentiometer-element.js";
import "@wokwi/elements/dist/esm/pushbutton-element.js";
import "@wokwi/elements/dist/esm/servo-element.js";

export interface WokwiSvg {
  viewBox: string;
  body: string;
}

type Props = Record<string, string | number | boolean>;
type Lit = HTMLElement & { updateComplete?: Promise<unknown> } & Record<string, unknown>;

const pending = new Map<string, Promise<WokwiSvg>>();
const done = new Map<string, WokwiSvg>();
let host: HTMLDivElement | null = null;
let seq = 0;

function stage(): HTMLDivElement {
  if (!host) {
    host = document.createElement("div");
    host.setAttribute("aria-hidden", "true");
    host.style.cssText =
      "position:fixed;left:-10000px;top:0;visibility:hidden;pointer-events:none;contain:strict;width:2000px;height:2000px";
    document.body.appendChild(host);
  }
  return host;
}

/** Writes the element's own CSS rules onto the shapes they match (simple selectors only). */
function inlineStyles(tag: string, root: ShadowRoot) {
  const ctor = customElements.get(tag) as unknown as {
    elementStyles?: { styleSheet?: CSSStyleSheet; cssText: string }[];
  };
  for (const s of ctor?.elementStyles ?? []) {
    let sheet = s.styleSheet;
    if (!sheet) {
      sheet = new CSSStyleSheet();
      sheet.replaceSync(s.cssText);
    }
    for (const rule of Array.from(sheet.cssRules)) {
      if (!(rule instanceof CSSStyleRule) || rule.selectorText.includes(":")) continue;
      let els: NodeListOf<Element>;
      try {
        els = root.querySelectorAll(rule.selectorText);
      } catch {
        continue;
      }
      for (const el of Array.from(els)) {
        if (!(el instanceof SVGElement)) continue;
        for (let i = 0; i < rule.style.length; i++) {
          const prop = rule.style[i];
          if (!el.style.getPropertyValue(prop))
            el.style.setProperty(prop, rule.style.getPropertyValue(prop));
        }
      }
    }
  }
}

async function render(tag: string, attrs: Record<string, string>, props: Props) {
  const el = document.createElement(tag) as Lit;
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
  for (const [k, v] of Object.entries(props)) el[k] = v;
  stage().appendChild(el);
  try {
    await el.updateComplete;
    const root = el.shadowRoot;
    if (!root) throw new Error(tag);
    const area = (s: SVGSVGElement) => {
      const r = s.getBoundingClientRect();
      return r.width * r.height;
    };
    const svg = Array.from(root.querySelectorAll("svg"))
      .filter((s) => !s.parentElement?.closest("svg"))
      .sort((a, b) => area(b) - area(a))[0];
    if (!svg) throw new Error(tag);
    inlineStyles(tag, root);
    const vb =
      svg.getAttribute("viewBox") ??
      `0 0 ${parseFloat(svg.getAttribute("width") ?? "0")} ${parseFloat(svg.getAttribute("height") ?? "0")}`;
    const p = `wk${++seq}-`;
    const body = svg.innerHTML
      .replace(/<!--[\s\S]*?-->/g, "")
      .replace(/\stabindex="[^"]*"/g, "")
      .replace(/\sid="([^"]+)"/g, ` id="${p}$1"`)
      .replace(/url\(#([^)]+)\)/g, `url(#${p}$1)`)
      .replace(/href="#([^"]+)"/g, `href="#${p}$1"`);
    const out = { viewBox: vb, body };
    return out;
  } finally {
    el.remove();
  }
}

function get(tag: string, attrs: Record<string, string>, props: Props, key: string) {
  let p = pending.get(key);
  if (!p) {
    p = render(tag, attrs, props).then((r) => {
      done.set(key, r);
      return r;
    });
    pending.set(key, p);
  }
  return p;
}

/** The SVG of a Wokwi part in a given state; the last one drawn until the new one is ready. */
export function useWokwi(
  tag: string,
  attrs: Record<string, string> | undefined,
  props: Props,
): WokwiSvg | null {
  const key = `${tag}|${JSON.stringify(attrs ?? {})}|${JSON.stringify(props)}`;
  const [last, setLast] = useState<WokwiSvg | null>(() => done.get(key) ?? null);
  useEffect(() => {
    let live = true;
    get(tag, attrs ?? {}, props, key).then(
      (r) => live && setLast(r),
      () => {},
    );
    return () => {
      live = false;
    };
    // `key` covers tag, attrs and props.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  return done.get(key) ?? last;
}
