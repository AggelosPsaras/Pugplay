import type { PointerEvent as Press } from "react";

/** Where something is over: the `data-drop` of what lies under the mouse, and on which half. */
export type Over = { drop: string; after: boolean } | null;

const FAR = 6;

/**
 * Follows a press until it is released. It becomes a drag once the mouse moves a little,
 * so a click stays a click. Escape stops it.
 */
export function drag(press: Press, label: string, on: { start: () => void; over: (o: Over) => void; end: (o: Over) => void }) {
  if (press.button !== 0 || press.ctrlKey || press.pointerType === "touch") return;
  const [x, y] = [press.clientX, press.clientY];
  let ghost: HTMLElement | undefined;
  let last: Over = null;

  const move = (e: PointerEvent) => {
    if (!ghost) {
      if (Math.hypot(e.clientX - x, e.clientY - y) < FAR) return;
      ghost = document.createElement("div");
      ghost.className = "ghost";
      ghost.textContent = label;
      document.body.append(ghost);
      document.body.classList.add("dragging");
      on.start();
    }
    ghost.style.translate = `${e.clientX + 14}px ${e.clientY + 12}px`;
    const el = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>("[data-drop]");
    const r = el?.getBoundingClientRect();
    const next = el && r && {
      drop: el.dataset.drop!,
      after: "down" in el.dataset ? e.clientY > r.top + r.height / 2 : e.clientX > r.left + r.width / 2,
    };
    if (next?.drop === last?.drop && next?.after === last?.after) return;
    last = next ?? null;
    on.over(last);
  };
  const stop = (o: Over) => {
    removeEventListener("pointermove", move);
    removeEventListener("pointerup", up);
    removeEventListener("pointercancel", cancel);
    removeEventListener("blur", cancel);
    removeEventListener("keydown", key, true);
    if (!ghost) return;
    ghost.remove();
    document.body.classList.remove("dragging");
    // Letting go also counts as a click on whatever is there.
    const click = (e: Event) => (e.stopPropagation(), e.preventDefault());
    addEventListener("click", click, true);
    setTimeout(() => removeEventListener("click", click, true));
    on.end(o);
  };
  const up = () => stop(last);
  const cancel = () => stop(null);
  const key = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || !ghost) return;
    e.preventDefault();
    e.stopPropagation();
    cancel();
  };
  addEventListener("pointermove", move);
  addEventListener("pointerup", up);
  addEventListener("pointercancel", cancel);
  addEventListener("blur", cancel);
  addEventListener("keydown", key, true);
}
