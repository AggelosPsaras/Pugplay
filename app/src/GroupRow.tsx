import { useEffect, useLayoutEffect, useRef, useState, type MouseEvent, type PointerEvent } from "react";
import type { Over } from "./drag";
import { fit, type Tab } from "./groups";
import { Plus } from "./Icons";

export type GroupTab = { id: number; name: string; count: number };
const GAP = 18;
/** Kept free for the + and what it turns into, so nothing moves when it does. */
const NEW = 124;

/** All, Favorites and the player's groups, on one line. */
export function Groups({ tab, all, favorites, groups, dragging, over, naming, onTab, onMenu, onMore, onDrag, onNaming, onCreate }: {
  tab: Tab;
  all: number;
  favorites: number;
  groups: GroupTab[];
  /** What is being dragged, if anything. */
  dragging: "games" | number | null;
  over: Over;
  /** Whether the name of a new group is being typed. */
  naming: boolean;
  onTab: (t: Tab) => void;
  onMenu: (e: MouseEvent<HTMLElement>, id: number) => void;
  onMore: (e: MouseEvent<HTMLElement>, hidden: GroupTab[]) => void;
  onDrag: (e: PointerEvent, g: GroupTab) => void;
  onNaming: (on: boolean) => void;
  /** False if the name can't be used. */
  onCreate: (name: string) => Promise<boolean>;
}) {
  const row = useRef<HTMLDivElement>(null);
  const measure = useRef<HTMLDivElement>(null);
  const plus = useRef<HTMLButtonElement>(null);
  const [room, setRoom] = useState(0);
  const [widths, setWidths] = useState<number[]>([]);
  const [listed, setListed] = useState(false);

  useLayoutEffect(() => {
    // Nothing to measure while another page is open.
    const look = () => row.current!.clientWidth && setRoom(row.current!.clientWidth);
    look();
    const o = new ResizeObserver(look);
    o.observe(row.current!);
    return () => o.disconnect();
  }, []);
  // Widths come from a hidden copy of the row, which has everything in it.
  useLayoutEffect(() => {
    const now = [...measure.current!.children].map((c) => Math.ceil(c.getBoundingClientRect().width));
    if (now.some((w) => w) && now.join() !== widths.join()) setWidths(now);
  });
  // Under More, the hidden groups show up as places to drop on.
  useEffect(() => {
    if (dragging === null) setListed(false);
    else if (over?.drop === "more") setListed(true);
  }, [dragging, over]);

  const [more = 0, first = 0, second = 0, ...rest] = widths;
  const left = room - first - (favorites ? GAP + second : 0) - GAP - NEW;
  const seen = fit(groups.map((_, i) => rest[i] ?? 0), left, GAP, more, groups.findIndex((g) => g.id === tab));
  const hidden = groups.filter((_, i) => !seen.includes(i));

  const text = (name: string, n: number) => <><span>{name}</span>{n > 0 && <i>{n}</i>}</>;
  const mark = (id: number) => {
    if (over?.drop !== `group:${id}` || dragging === id) return undefined;
    return dragging === "games" ? "into" : over.after ? "after" : "before";
  };
  return (
    <div className="groups" role="group" aria-label="Groups" ref={row}>
      <button aria-pressed={tab === "all"} onClick={() => onTab("all")}>{text("All", all)}</button>
      {favorites > 0 && <button aria-pressed={tab === "favorites"} onClick={() => onTab("favorites")}>{text("Favorites", favorites)}</button>}
      {seen.map((i) => groups[i]).map((g) => (
        <button
          key={g.id}
          className={mark(g.id)}
          title={g.name}
          data-drop={`group:${g.id}`}
          aria-pressed={tab === g.id}
          onClick={() => onTab(g.id)}
          onContextMenu={(e) => onMenu(e, g.id)}
          onPointerDown={(e) => onDrag(e, g)}
        >
          {text(g.name, g.count)}
        </button>
      ))}
      {hidden.length > 0 && (
        <span className="more">
          <button data-drop="more" aria-haspopup="menu" onClick={(e) => onMore(e, hidden)}>More</button>
          {listed && (
            <span className="menu">
              {hidden.map((g) => <button key={g.id} tabIndex={-1} className={mark(g.id)} data-drop={`group:${g.id}`} data-down="">{g.name}</button>)}
            </span>
          )}
        </span>
      )}
      {naming ? (
        <NewGroup
          onCreate={onCreate}
          onClose={(back) => {
            onNaming(false);
            // The + is only there again after this.
            if (back) requestAnimationFrame(() => plus.current?.focus());
          }}
        />
      ) : dragging === "games" ? (
        <span className={over?.drop === "new" ? "new into" : "new"} data-drop="new">+ New group</span>
      ) : (
        <button ref={plus} className="add" aria-label="New group" title="New group" onClick={() => onNaming(true)}><Plus /></button>
      )}
      <div className="measure" ref={measure} inert aria-hidden>
        <button>More</button>
        <button>{text("All", all)}</button>
        <button>{text("Favorites", favorites)}</button>
        {groups.map((g) => <button key={g.id}>{text(g.name, g.count)}</button>)}
      </div>
    </div>
  );
}

function NewGroup({ onCreate, onClose }: { onCreate: (name: string) => Promise<boolean>; onClose: (back: boolean) => void }) {
  const [name, setName] = useState("");
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        onCreate(name).then((ok) => ok && onClose(true));
      }}
    >
      <input
        autoFocus
        aria-label="Name of the new group"
        placeholder="Group name"
        maxLength={40}
        value={name}
        onChange={(e) => setName(e.target.value)}
        onBlur={() => !name.trim() && onClose(false)}
        onKeyDown={(e) => {
          if (e.key !== "Escape") return;
          e.preventDefault();
          onClose(true);
        }}
      />
    </form>
  );
}
