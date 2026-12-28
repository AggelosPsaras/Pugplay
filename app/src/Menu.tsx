import { useEffect, useLayoutEffect, useRef, useState, type MouseEvent } from "react";
import { Back, Check } from "./Icons";

export type MenuItem = {
  label: string;
  run?: () => void;
  /** Gives it a checkmark. The menu stays open, so several can be changed. */
  checked?: boolean | "mixed";
  note?: string | number;
  /** Opens another list in place of this one. */
  items?: MenuItem[];
  /** Asks for a name first. `save` gives false if it can't be used. */
  ask?: { value?: string; save: (name: string) => Promise<boolean> };
  /** Right-click, or the menu key. */
  context?: (e: MouseEvent<HTMLElement>) => void;
};

/** Right-click menu. Arrow keys move, Escape goes back or closes. */
export function Menu({ x, y, title, items, onClose }: {
  x: number;
  y: number;
  title: string;
  items: MenuItem[];
  onClose: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ left: x, top: y });
  // Places in the list, as names can change or be alike.
  const [inside, setInside] = useState<number | null>(null);
  const [asking, setAsking] = useState<number | null>(null);
  const came = useRef(0);

  const sub = inside === null ? undefined : items[inside];
  const list = sub?.items ?? items;
  const ask = asking === null ? undefined : list[asking]?.ask;

  useLayoutEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    return () => before?.focus({ preventScroll: true });
  }, []);
  useLayoutEffect(() => {
    const all = ref.current!.querySelectorAll<HTMLElement>("[role^=menuitem]");
    (all[came.current] ?? all[0])?.focus();
    came.current = 0;
  }, [inside, asking]);
  useLayoutEffect(() => {
    const r = ref.current!.getBoundingClientRect();
    setPos({
      left: Math.max(8, Math.min(x, innerWidth - r.width - 8)),
      top: Math.max(8, Math.min(y, innerHeight - r.height - 8)),
    });
  }, [x, y, inside, asking, list.length]);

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

  function back() {
    if (asking !== null) {
      came.current = asking;
      setAsking(null);
    } else if (inside !== null) {
      came.current = inside;
      setInside(null);
    } else onClose();
  }
  function choose(m: MenuItem, i: number) {
    if (m.items) setInside(i);
    else if (m.ask) setAsking(i);
    else if (m.checked !== undefined) m.run?.();
    else {
      onClose();
      m.run?.();
    }
  }

  return (
    <div
      ref={ref}
      className="menu"
      role="menu"
      aria-label={sub?.label ?? title}
      style={pos}
      onKeyDown={(e) => {
        if (e.key === "Escape" || e.key === "Tab") {
          e.preventDefault();
          if (e.key === "Tab") onClose();
          else back();
          return;
        }
        if (ask) return;
        const all = [...ref.current!.querySelectorAll<HTMLElement>("[role^=menuitem]")];
        const i = all.indexOf(document.activeElement as HTMLElement);
        if (e.key === "ArrowRight" && list[i]?.items) setInside(i);
        if (e.key === "ArrowLeft" && sub) back();
        const to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: -1 }[e.key];
        if (to === undefined) return;
        e.preventDefault();
        all.at(to % all.length)?.focus();
      }}
    >
      {sub ? <button className="up" tabIndex={-1} onClick={back}><Back />{sub.label}</button> : <p>{title}</p>}
      {ask ? <Name value={ask.value} save={ask.save} label={list[asking!].label} onDone={onClose} /> : list.map((m, i) => (
        <button
          key={i}
          role={m.checked === undefined ? "menuitem" : "menuitemcheckbox"}
          aria-checked={m.checked}
          aria-haspopup={m.items ? "menu" : undefined}
          onClick={() => choose(m, i)}
          onContextMenu={m.context}
        >
          {m.checked !== undefined && <span className={`box ${m.checked}`}>{m.checked === true && <Check />}</span>}
          <span>{m.label}</span>
          {m.note !== undefined && <small>{m.note}</small>}
          {m.items && <Back />}
        </button>
      ))}
    </div>
  );
}

function Name({ value = "", label, save, onDone }: { value?: string; label: string; save: (name: string) => Promise<boolean>; onDone: () => void }) {
  const [name, setName] = useState(value);
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        save(name).then((ok) => ok && onDone());
      }}
    >
      <input autoFocus aria-label={label} placeholder="Group name" maxLength={40} value={name} onFocus={(e) => e.target.select()} onChange={(e) => setName(e.target.value)} />
    </form>
  );
}
