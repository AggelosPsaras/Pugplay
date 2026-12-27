/** Colours taken from artwork. Pixels are RGBA, as a canvas gives them. */
export type Rgb = [number, number, number];

const channel = (v: number) => {
  v /= 255;
  return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
};
/** How bright a colour looks, from 0 to 1. */
export const luminance = ([r, g, b]: Rgb) => 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);

export function contrast(a: Rgb, b: Rgb): number {
  const [x, y] = [luminance(a), luminance(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

function hueAndStrength([r, g, b]: Rgb): [hue: number, strength: number] {
  const max = Math.max(r, g, b);
  const d = max - Math.min(r, g, b);
  if (!d) return [0, 0];
  const h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h / 6, d / 255];
}

/** The colour that stands out most, or a grey if there isn't one. */
export function mainColour(pixels: ArrayLike<number>): Rgb {
  const BINS = 24;
  const bins = Array.from({ length: BINS }, () => [0, 0, 0, 0]);
  const all = [0, 0, 0, 0];
  for (let i = 0; i + 3 < pixels.length; i += 4) {
    if (pixels[i + 3] < 128) continue;
    const c: Rgb = [pixels[i], pixels[i + 1], pixels[i + 2]];
    const [hue, strength] = hueAndStrength(c);
    for (const [to, weight] of [[all, 1], [bins[Math.floor(hue * BINS) % BINS], strength ** 2]] as const) {
      for (let k = 0; k < 3; k++) to[k] += c[k] * weight;
      to[3] += weight;
    }
  }
  // Neighbouring hues belong together: red sits on both sides of 0.
  const around = (i: number) => bins[i][3] + (bins[(i + 1) % BINS][3] + bins[(i + BINS - 1) % BINS][3]) / 2;
  const best = bins[bins.map((_, i) => i).reduce((a, b) => (around(b) > around(a) ? b : a))];
  const from = best[3] > all[3] * 0.004 ? best : all;
  return from[3] ? ([0, 1, 2].map((k) => Math.round(from[k] / from[3])) as Rgb) : [18, 16, 15];
}

/** Every background is this bright, whatever its colour, so text always reads the same. */
const BACKGROUND = 0.012;

/** A soft, dark background in the same hue. */
export function tint(c: Rgb): Rgb {
  const grey = (c[0] + c[1] + c[2]) / 3;
  const [, strength] = hueAndStrength(c);
  // Strong colours are calmed down; greys stay grey.
  const keep = strength > 0.35 ? 0.35 / strength : 1;
  const soft = c.map((v) => Math.max(grey + (v - grey) * keep, 1)) as Rgb;
  let [low, high] = [0, 1];
  for (let i = 0; i < 24; i++) {
    const mid = (low + high) / 2;
    if (luminance(soft.map((v) => v * mid) as Rgb) > BACKGROUND) high = mid;
    else low = mid;
  }
  return soft.map((v) => Math.round(v * low)) as Rgb;
}

/** Whether much of a logo is too dark for our backgrounds, so it needs a light outline. */
export function darkLogo(pixels: ArrayLike<number>): boolean {
  let [clear, n] = [0, 0];
  for (let i = 0; i + 3 < pixels.length; i += 4) {
    if (pixels[i + 3] < 128) continue;
    if (luminance([pixels[i], pixels[i + 1], pixels[i + 2]]) > 0.14) clear++;
    n++;
  }
  return clear < n * 0.35;
}
