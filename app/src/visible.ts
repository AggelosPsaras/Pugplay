import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import type { Window } from "./now";

// Asked of the app, because the page counts as visible even when minimised.
let visible = true;
const waiting = new Set<() => void>();
const set = (v: boolean) => {
  visible = v;
  // The style sheet stops all movement while this is set.
  document.documentElement.toggleAttribute("data-hidden", !v);
  for (const f of [...waiting]) f();
};
const ready = listen<boolean>("visible", (e) => set(e.payload));
ready.then(api.visible).then(set, () => {});

export const shown: Window = {
  visible: () => visible,
  onChange: (f) => {
    waiting.add(f);
    return () => waiting.delete(f);
  },
};

/** Whether Windows has animations turned off. */
const still = matchMedia("(prefers-reduced-motion: reduce)");
export const calm = {
  now: () => still.matches,
  onChange: (f: () => void) => {
    still.addEventListener("change", f);
    return () => still.removeEventListener("change", f);
  },
};

/** Runs `f` now, or once when the window can be seen again. */
export function whenVisible(f: () => void): () => void {
  if (visible) {
    f();
    return () => {};
  }
  const off = shown.onChange(() => {
    if (!visible) return;
    off();
    f();
  });
  return off;
}
