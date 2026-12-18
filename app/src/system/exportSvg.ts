/** A standalone copy of the canvas: CSS colours and fonts written into each element. */
const PROPS = [
  "fill",
  "stroke",
  "stroke-width",
  "stroke-dasharray",
  "opacity",
  "font-size",
  "font-family",
  "font-weight",
  "text-anchor",
  "dominant-baseline",
];

export function standaloneSvg(
  svg: SVGSVGElement,
  box: { x: number; y: number; w: number; h: number },
  background: string,
): string {
  const clone = svg.cloneNode(true) as SVGSVGElement;
  const src = [svg, ...svg.querySelectorAll("*")];
  const dst = [clone, ...clone.querySelectorAll("*")];
  src.forEach((el, i) => {
    const cs = getComputedStyle(el);
    const style = PROPS.map((p) => `${p}:${cs.getPropertyValue(p)}`).join(";");
    (dst[i] as SVGElement).setAttribute("style", style);
    (dst[i] as SVGElement).removeAttribute("class");
  });
  clone.querySelectorAll("[data-export=skip]").forEach((e) => e.remove());
  const view = clone.querySelector("[data-export=view]");
  view?.removeAttribute("transform");
  clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  clone.setAttribute("viewBox", `${box.x} ${box.y} ${box.w} ${box.h}`);
  clone.setAttribute("width", String(Math.round(box.w)));
  clone.setAttribute("height", String(Math.round(box.h)));
  const bg = document.createElementNS("http://www.w3.org/2000/svg", "rect");
  bg.setAttribute("x", String(box.x));
  bg.setAttribute("y", String(box.y));
  bg.setAttribute("width", String(box.w));
  bg.setAttribute("height", String(box.h));
  bg.setAttribute("fill", background);
  clone.insertBefore(bg, clone.firstChild);
  return new XMLSerializer().serializeToString(clone);
}

/** The SVG drawn at twice its size into a PNG. */
export async function svgToPng(text: string, w: number, h: number): Promise<Uint8Array> {
  const img = new Image();
  const url = URL.createObjectURL(new Blob([text], { type: "image/svg+xml" }));
  try {
    await new Promise<void>((ok, bad) => {
      img.onload = () => ok();
      img.onerror = () => bad(new Error("svg"));
      img.src = url;
    });
    const c = document.createElement("canvas");
    c.width = Math.round(w * 2);
    c.height = Math.round(h * 2);
    const g = c.getContext("2d");
    if (!g) throw new Error("canvas");
    g.scale(2, 2);
    g.drawImage(img, 0, 0, w, h);
    const blob = await new Promise<Blob | null>((ok) => c.toBlob(ok, "image/png"));
    if (!blob) throw new Error("png");
    return new Uint8Array(await blob.arrayBuffer());
  } finally {
    URL.revokeObjectURL(url);
  }
}
