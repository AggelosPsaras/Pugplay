import { useEffect, useLayoutEffect, useRef, useState } from "react";

export type MenuItem = { label: string; run: () => void };

/** Right-click menu. Arrow keys move, Escape closes. */
export function Menu({ x, y, title, items, onClose }: {
  x: number;
  y: number;
  title: string;
  items: MenuItem[];
  onClose: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ left: x, top: y });

  useLayoutEffect(() => {
    const r = ref.current!.getBoundingClientRect();
    setPos({
      left: Math.max(8, Math.min(x, innerWidth - r.width - 8)),
      top: Math.max(8, Math.min(y, innerHeight - r.height - 8)),
    });
    const before = document.activeElement as HTMLElement | null;
    ref.current!.querySelector("button")?.focus();
    return () => before?.focus({ preventScroll: true });
  }, [x, y]);

  useEffect(() => {
    const away = (e: Event) => {
      if (!ref.current?.contains(e.target as Node)) onClose();
    };
    addEventListener("mousedown", away);
    addEventListener("scroll", away, true);
    addEventListener("blur", onClose);
    return () => {
      removeEventListener("mousedown", away);
      removeEventListener("scroll", away, true);
      removeEventListener("blur", onClose);
    };
  }, [onClose]);

  return (
    <div
      ref={ref}
      className="menu"
      role="menu"
      aria-label={title}
      style={pos}
      onKeyDown={(e) => {
        if (e.key === "Escape" || e.key === "Tab") {
          e.preventDefault();
          onClose();
        }
        const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
        if (!step) return;
        e.preventDefault();
        const all = [...ref.current!.querySelectorAll("button")];
        const i = all.indexOf(document.activeElement as HTMLButtonElement);
        all[(i + step + all.length) % all.length].focus();
      }}
    >
      <p>{title}</p>
      {items.map((m) => (
        <button key={m.label} role="menuitem" onClick={() => { onClose(); m.run(); }}>{m.label}</button>
      ))}
    </div>
  );
}
