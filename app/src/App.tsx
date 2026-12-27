import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type CSSProperties, type MouseEvent } from "react";
import { api, isMinecraft, plain, type Game, type Running, type Status } from "./api";
import { open } from "@tauri-apps/plugin-dialog";
import { AddGame, CoverPicker, LauncherPicker, Settings } from "./Dialogs";
import { Card } from "./Card";
import { GamePage } from "./GamePage";
import { Hero } from "./Hero";
import { Plus, Search, Sliders } from "./Icons";
import { Logo } from "./Logo";
import { byRecent, live, playLabel, shelf, type State } from "./now";
import { Storage } from "./Storage";
import { Menu, type MenuItem } from "./Menu";
import { STAY } from "./rotate";
import { calm, shown as shownWindow, whenVisible } from "./visible";
import pug from "./pug.svg";

type Sort = "recent" | "played" | "name" | "size";
type Toast = { text: string; bad?: boolean; undo?: () => void };
const SORTS: [Sort, string][] = [["name", "Name"], ["recent", "Recent"], ["played", "Most played"], ["size", "Size"]];
const COVER = { min: 110, max: 270, normal: 160 };
const NOTHING: Running[] = [];
/** Stands beside the launchers as a filter. No launcher has this name. */
const FAVORITES = "*favorites";

const byName = (a: Game, b: Game) => a.name.localeCompare(b.name);
const ORDER: Record<Exclude<Sort, "recent">, (a: Game, b: Game) => number> = {
  played: (a, b) => b.played - a.played || byName(a, b),
  name: byName,
  size: (a, b) => (b.size ?? -1) - (a.size ?? -1) || byName(a, b),
};

export default function App() {
  const [games, setGames] = useState<Game[] | null>(null);
  const [status, setStatus] = useState<Status | null>(null);
  const [query, setQuery] = useState("");
  const [store, setStore] = useState("");
  const [sort, setSort] = useState<Sort>(() => (localStorage.getItem("gridSort") as Sort) || "name");
  const [names, setNames] = useState(() => localStorage.getItem("showNames") === "1");
  const [cover, setCover] = useState(() => Number(localStorage.getItem("coverSize")) || COVER.normal);
  const [dialog, setDialog] = useState<"add" | "settings" | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; game: Game } | null>(null);
  const [toast, setToast] = useState<Toast | null>(null);
  const [page, setPage] = useState<"library" | "storage">("library");
  const [rotate, setRotate] = useState(() => localStorage.getItem("rotate") !== "0");
  const noMotion = useSyncExternalStore(calm.onChange, calm.now);
  // When a thumbnail was last clicked, while that still holds the rotation.
  const [stopped, setStopped] = useState<number | false>(false);
  // The recent game to show large, instead of the running or last one.
  const [picked, setPicked] = useState<string | null>(null);
  const [openId, setOpenId] = useState<string | null>(null);
  // Set while choosing a Minecraft launcher; `start` opens it afterwards.
  const [choosing, setChoosing] = useState<{ game: Game; start: boolean } | null>(null);
  const [coverFor, setCoverFor] = useState<Game | null>(null);
  const search = useRef<HTMLInputElement>(null);
  const starting = useRef(new Map<string, number>());
  const [justStarted, setJustStarted] = useState<string | null>(null);

  const fail = useCallback((e: unknown) => setToast({ text: String(e), bad: true }), []);
  const load = useCallback(() => api.library().then(setGames, fail), [fail]);
  const closeMenu = useCallback(() => setMenu(null), []);
  const closePage = useCallback(() => setOpenId(null), []);

  useEffect(() => {
    // News can come many at a time, and waits while the window is hidden.
    let soon = 0;
    let stop = () => {};
    const later = () => {
      soon ||= window.setTimeout(() => {
        soon = 0;
        stop();
        stop = whenVisible(load);
      }, 250);
    };
    load();
    api.status().then(setStatus, fail);
    const off = listen<Status>("status", (e) => {
      setStatus(e.payload);
      later();
    });
    const arriving = [listen("covers", later), listen("sizes", later)];
    addEventListener("focus", load);
    return () => {
      clearTimeout(soon);
      stop();
      for (const a of arriving) a.then((f) => f());
      off.then((f) => f());
      removeEventListener("focus", load);
    };
  }, [load, fail]);

  // Now, and after every scan.
  const lastScan = status?.lastScan;
  useEffect(() => {
    if (lastScan === undefined) return;
    load().then(() => api.findCovers(true)).catch(fail);
  }, [lastScan, load, fail]);

  // A clicked game stays for a while, or until the window is opened again.
  useEffect(() => {
    if (!stopped) return;
    const go = () => setStopped(false);
    const t = setTimeout(go, STAY);
    const off = shownWindow.onChange(() => shownWindow.visible() && go());
    return () => {
      clearTimeout(t);
      off();
    };
  }, [stopped]);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), toast.undo ? 8000 : 5000);
    return () => clearTimeout(t);
  }, [toast]);

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLInputElement;
      if ((e.ctrlKey && e.key === "f") || (e.key === "/" && !typing)) {
        e.preventDefault();
        setOpenId(null);
        setPage("library");
        search.current?.focus();
        search.current?.select();
      }
    };
    const noMenu = (e: Event) => {
      if (!(e.target instanceof HTMLInputElement)) e.preventDefault();
    };
    addEventListener("keydown", key);
    addEventListener("contextmenu", noMenu);
    return () => {
      removeEventListener("keydown", key);
      removeEventListener("contextmenu", noMenu);
    };
  }, []);

  const all = games ?? [];
  const playing = status?.playing ?? NOTHING;
  const now = live(all, playing);
  const stateOf = (g: Game): State =>
    playing.some((p) => p.id === g.id) ? "running" : status?.client.includes(g.id) ? "client" : undefined;
  const stores = useMemo(() => {
    const n = new Map<string, number>();
    for (const g of all) n.set(g.store, (n.get(g.store) ?? 0) + 1);
    return [...n].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  }, [all]);
  // The last game of a launcher can be ignored while it's the chosen filter.
  const filter = store === FAVORITES || stores.some(([s]) => s === store) ? store : "";
  const favorites = all.filter((g) => g.favorite).length;
  const shown = useMemo(() => {
    const q = plain(query);
    return all
      .filter((g) => (!filter || (filter === FAVORITES ? g.favorite : g.store === filter)) && plain(g.name).includes(q))
      .sort(sort === "recent" ? byRecent(playing) : ORDER[sort]);
  }, [all, query, filter, sort, playing]);
  const recent = useMemo(() => shelf(all, playing), [all, playing]);
  // A game starting or stopping takes over again.
  const front = playing.map((p) => p.id).join();
  useEffect(() => {
    setPicked(null);
    setStopped(false);
  }, [front]);
  const featured = recent.find((g) => g.id === picked) ?? recent[0];
  // Gone from the list means ignored or uninstalled, which also closes its page.
  const opened = all.find((g) => g.id === openId);
  const browsing = !query && !filter;

  function play(g: Game) {
    // A double click must not start the game twice.
    const now = Date.now();
    if (now - (starting.current.get(g.id) ?? 0) < 4000) return;
    starting.current.set(g.id, now);
    setJustStarted(g.id);
    setTimeout(() => setJustStarted((id) => (id === g.id ? null : id)), 4000);
    api.play(g.id).then(
      ({ launcher, choose }) => {
        if (choose) {
          starting.current.delete(g.id);
          setChoosing({ game: g, start: true });
        } else {
          setToast({ text: launcher ? `Opened ${launcher}. Press play there to start ${g.name}.` : `Starting ${g.name}` });
        }
      },
      fail,
    );
  }

  function ignore(g: Game) {
    const set = (on: boolean) => api.setIgnored(g.id, on).then(load, fail);
    set(true);
    setToast({ text: `${g.name} is now ignored`, undo: () => set(false) });
  }

  /** For a game added by hand whose program is in a shared folder. */
  async function chooseFolder(id: string, name: string) {
    const folder = await open({ directory: true, title: `Choose the folder ${name} is installed in` });
    if (!folder) return;
    await api.chooseFolder(id, folder);
    await load();
  }

  function refreshSize(g: Game) {
    api
      .refreshSize(g.id)
      .then(() => {
        setToast({ text: `Counting ${g.name} again. This waits while a game is running.` });
        return load();
      })
      .catch(fail);
  }

  function refreshCover(g: Game) {
    setToast({ text: `Looking for a cover for ${g.name}` });
    api
      .refreshCover(g.id)
      .then((found) => {
        setToast({ text: found ? `Refreshed the cover for ${g.name}` : `No good match for ${g.name}, so it shows its name` });
        return load();
      })
      .catch(fail);
  }

  function actionsFor(g: Game): MenuItem[] {
    const items: MenuItem[] = [{
      label: g.favorite ? "Remove from favorites" : "Add to favorites",
      run: () => {
        api.setFavorite(g.id, !g.favorite).then(() => {
          setToast({ text: g.favorite ? `Removed ${g.name} from favorites` : `Added ${g.name} to favorites` });
          return load();
        }).catch(fail);
      },
    }];
    if (isMinecraft(g)) items.push({ label: "Change launcher", run: () => setChoosing({ game: g, start: false }) });
    if (g.hasFolder) items.push({ label: "Open install folder", run: () => void api.openFolder(g.id).catch(fail) });
    items.push({ label: "Set custom cover", run: () => setCoverFor(g) });
    // A custom cover stays until it is removed, so there is nothing to refresh.
    if (g.customCover) items.push({ label: "Remove custom cover", run: () => void api.clearCover(g.id).then(load, fail) });
    else items.push({ label: "Refresh cover", run: () => refreshCover(g) });
    if (g.sizeState !== "ask") items.push({ label: "Refresh size", run: () => refreshSize(g) });
    if (g.store === "Manual") {
      items.push({ label: "Choose game folder", run: () => void chooseFolder(g.id, g.name).catch(fail) });
    }
    items.push({ label: "Ignore this game", run: () => ignore(g) });
    return items;
  }

  function openMenu(e: MouseEvent<HTMLElement>, g: Game) {
    e.preventDefault();
    e.stopPropagation();
    const r = e.currentTarget.getBoundingClientRect();
    // The menu key reports no useful position.
    const mouse = e.clientX > 0 && e.button === 2;
    setMenu({ x: mouse ? e.clientX : r.left + 16, y: mouse ? e.clientY : r.top + 16, game: g });
  }

  return (
    <>
      <header className="top">
        <div className="brand"><Logo awake={playing.length > 0} /><span>PugPlay</span></div>
        <nav>
          {(["library", "storage"] as const).map((p) => (
            <button
              key={p}
              aria-current={page === p ? "page" : undefined}
              onClick={() => {
                setPage(p);
                setOpenId(null);
              }}
            >
              {p === "library" ? "Library" : "Storage"}
            </button>
          ))}
        </nav>
        <label className="search">
          <Search />
          <input
            ref={search}
            type="search"
            placeholder="Search your games"
            aria-label="Search your games"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setOpenId(null);
              setPage("library");
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape") setQuery("");
              if (e.key === "Enter" && query && shown.length === 1) setOpenId(shown[0].id);
            }}
          />
        </label>
        <Tracking status={status} game={now[0]?.game.name} />
        <button className="icon" aria-label="Add a game" title="Add a game" onClick={() => setDialog("add")}><Plus /></button>
        <button className="icon" aria-label="Settings" title="Settings" onClick={() => setDialog("settings")}><Sliders /></button>
      </header>

      {page === "storage" && (
        <main inert={!!opened}>
          <Storage games={all} onOpen={(g) => setOpenId(g.id)} onError={fail} />
        </main>
      )}
      <main inert={!!opened} hidden={page !== "library"}>
        {browsing && featured && (
          <Hero
            games={recent}
            featured={featured}
            stateOf={stateOf}
            sinceOf={(g) => now.find((l) => l.game.id === g.id)?.since}
            startingId={justStarted}
            rotate={rotate && !noMotion}
            stopped={stopped !== false}
            busy={!!(menu || dialog || choosing || coverFor || opened)}
            onNext={setPicked}
            onFeature={(g) => {
              setPicked(g.id);
              setStopped(Date.now());
            }}
            onOpen={(g) => setOpenId(g.id)}
            onPlay={(g) => {
              setPicked(g.id);
              play(g);
            }}
            onMenu={openMenu}
          />
        )}

        <section>
          <div className="bar">
            <div className="stores" role="group" aria-label="Launcher">
              <button aria-pressed={!filter} onClick={() => setStore("")}>All <i>{all.length}</i></button>
              <button aria-pressed={filter === FAVORITES} onClick={() => setStore(FAVORITES)}>Favorites <i>{favorites}</i></button>
              {stores.map(([s, n]) => (
                <button key={s} aria-pressed={filter === s} onClick={() => setStore(s)}>{s} <i>{n}</i></button>
              ))}
            </div>
            <label className="scale">
              Cover size
              <input
                type="range"
                min={COVER.min}
                max={COVER.max}
                step={10}
                value={cover}
                onChange={(e) => {
                  setCover(Number(e.target.value));
                  localStorage.setItem("coverSize", e.target.value);
                }}
              />
            </label>
            <label className="sort">
              Sort by
              <select
                value={sort}
                onChange={(e) => {
                  setSort(e.target.value as Sort);
                  localStorage.setItem("gridSort", e.target.value);
                }}
              >
                {SORTS.map(([v, label]) => <option key={v} value={v}>{label}</option>)}
              </select>
            </label>
          </div>
          <div className="grid" style={{ "--cover": `${cover}px` } as CSSProperties}>
            {shown.map((g) => (
              <Card
                key={g.id}
                game={g}
                named={names}
                bySize={sort === "size"}
                state={stateOf(g)}
                onOpen={() => setOpenId(g.id)}
                onPlay={() => play(g)}
                onMenu={(e) => openMenu(e, g)}
              />
            ))}
          </div>
          {games && shown.length === 0 && (
            <div className="empty">
              <img src={pug} alt="" />
              <p>{filter === FAVORITES && !favorites ? "No favorites yet. Right-click a cover to add one." : all.length ? `Nothing here matches "${query}"` : "No games found yet"}</p>
              {filter !== FAVORITES && <button className="quiet" onClick={() => setDialog("add")}>Add a game</button>}
            </div>
          )}
        </section>
      </main>
      {opened && (
        <GamePage
          key={opened.id}
          game={opened}
          back={page === "library" ? "Library" : "Storage"}
          onFolder={() => void chooseFolder(opened.id, opened.name).catch(fail)}
          state={stateOf(opened)}
          since={now.find((l) => l.game.id === opened.id)?.since}
          actions={actionsFor(opened)}
          onPlay={() => play(opened)}
          onClose={closePage}
        />
      )}

      {menu && <Menu x={menu.x} y={menu.y} title={menu.game.name} items={[
        // Already open, so there is nothing to start.
        ...(stateOf(menu.game) ? [] : [{ label: playLabel(menu.game, undefined), run: () => play(menu.game) }]),
        ...actionsFor(menu.game),
      ]} onClose={closeMenu} />}
      {dialog === "add" && (
        <AddGame
          onClose={() => setDialog(null)}
          onAdded={(name, id, ask) => {
            setDialog(null);
            setToast({ text: `Added ${name}` });
            load().then(() => api.findCovers(true)).catch(fail);
            if (ask) {
              setOpenId(id);
              chooseFolder(id, name).catch(fail);
            }
          }}
        />
      )}
      {choosing && (
        <LauncherPicker
          onClose={() => setChoosing(null)}
          onChosen={(name) => {
            setChoosing(null);
            load();
            if (choosing.start) play(choosing.game);
            else setToast({ text: `Minecraft now opens with ${name}` });
          }}
        />
      )}
      {coverFor && (
        <CoverPicker
          game={coverFor}
          onClose={() => setCoverFor(null)}
          onDone={() => {
            setCoverFor(null);
            load();
          }}
        />
      )}
      {dialog === "settings" && <Settings
        scan={status}
        names={names}
        onNames={(on) => {
          setNames(on);
          localStorage.setItem("showNames", on ? "1" : "0");
        }}
        rotate={rotate}
        noMotion={noMotion}
        onRotate={(on) => {
          setRotate(on);
          localStorage.setItem("rotate", on ? "1" : "0");
        }}
        onClose={() => setDialog(null)} onChanged={load} onError={fail} />}
      <div className="toasts" role="status">
        {toast && (
          <div className={toast.bad ? "toast bad" : "toast"}>
            {toast.text}
            {toast.undo && <button onClick={() => { toast.undo!(); setToast(null); }}>Undo</button>}
          </div>
        )}
      </div>
    </>
  );
}

function Tracking({ status, game }: { status: Status | null; game?: string }) {
  if (!status) return null;
  if (status.error) return <p className="tracking off" title={status.error}>Tracking failed to start</p>;
  if (!status.tracking) {
    return <p className="tracking off" title="PugPlay takes over when it stops">Another copy is tracking</p>;
  }
  return <p className={game ? "tracking game-on" : "tracking"} title={game}>{game ? `Playing ${game}` : "Tracking"}</p>;
}
