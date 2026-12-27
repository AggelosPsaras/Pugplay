/** Rules for the rotating banner, kept apart from the page so they can be tested. */

export const EVERY = 8;
/** How long a clicked game stays before the banner moves on, in milliseconds. */
export const STAY = 30_000;
/** How long one game fades into the next, in milliseconds. */
export const FADE = 450;

export type Rotation = {
  /** The setting is on and Windows animations are too. */
  on: boolean;
  games: number;
  /** A thumbnail was clicked a moment ago. */
  stopped: boolean;
  running: boolean;
  windowVisible: boolean;
  bannerVisible: boolean;
  hovered: boolean;
  focused: boolean;
  /** Play is being pressed. */
  pressed: boolean;
  /** A menu, dialog or another page is open. */
  busy: boolean;
};

/** "off" shows no progress line, "paused" holds it where it is. */
export function rotation(r: Rotation): "off" | "paused" | "going" {
  if (!r.on || r.games < 2 || r.stopped || r.running) return "off";
  const held = !r.windowVisible || !r.bannerVisible || r.hovered || r.focused || r.pressed || r.busy;
  return held ? "paused" : "going";
}

export function nextAfter(ids: string[], id: string): string {
  return ids[(ids.indexOf(id) + 1) % ids.length];
}

/** The game a press is meant for. Early in a fade, the old one is still what you see. */
export function meant(now: string, before: string | undefined, sinceChange: number): string {
  return before && sinceChange < FADE / 2 ? before : now;
}
