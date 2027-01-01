import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type CSSProperties, type MouseEvent, type PointerEvent } from "react";
import { api, isMinecraft, plain, type Game, type Running, type Status } from "./api";
import { open } from "@tauri-apps/plugin-dialog";
import { AddGame, CoverPicker, LauncherPicker, Welcome } from "./Dialogs";
import { Card } from "./Card";
import { coverSize } from "./cover";
import { drag, type Over } from "./drag";
import { GamePage } from "./GamePage";
import { Groups, type GroupTab } from "./GroupRow";
import { checked, inTab, moved, openTab, savedTab, type Group, type Tab } from "./groups";
import { Hero } from "./Hero";
import { afterSeeing, unreadPatches, type News } from "./news";
import { NewsPage } from "./NewsPage";
import { Close, Funnel, Plus, Search, Sliders } from "./Icons";
import { Loading } from "./Loading";
import { byRecent, live, playLabel, shelf, type State } from "./now";
import { Settings } from "./Settings";
import { PluginPage, PluginsPage } from "./PluginsPage";
import type { Plugin } from "./plugins";
import { Storage } from "./Storage";
import { Menu, type MenuItem } from "./Menu";
import { STAY } from "./rotate";
import { calm, shown as shownWindow, whenVisible } from "./visible";
import pug from "../../logo/pugplay-pug-small.svg";

type Sort = "recent" | "played" | "name" | "size";
type Toast = { text: string; bad?: boolean; undo?: () => void };
const SORTS: [Sort, string][] = [["name", "Name"], ["recent", "Recent"], ["played", "Most played"], ["size", "Size"]];
const PAGES = { library: "Library", news: "News", storage: "Storage", plugins: "Plugins" };
type Page = keyof typeof PAGES | { plugin: string };
const NOTHING: Running[] = [];
const NO_STORES: string[] = [];
/** What a menu is for. */
type For =
  | { kind: "games"; ids: string[] }
  /** The groups of one game, from its page. */
  | { kind: "groups"; ids: string[] }
  | { kind: "group"; id: number }
  | { kind: "more"; ids: number[] }
  | { kind: "launchers" };

const byName = (a: Game, b: Game) => a.name.localeCompare(b.name);
const ORDER: Record<Exclude<Sort, "recent">, (a: Game, b: Game) => number> = {
  played: (a, b) => b.played - a.played || byName(a, b),
  name: byName,
  size: (a, b) => (b.size ?? -1) - (a.size ?? -1) || byName(a, b),
};

export default function App() {
  const [games, setGames] = useState<Game[] | null>(null);
  const [ready, setReady] = useState(false);
  const [status, setStatus] = useState<Status | null>(null);
  const [query, setQuery] = useState("");
  const [groups, setGroups] = useState<Group[]>([]);
  const [wantTab, setWantTab] = useState(() => savedTab(localStorage.getItem("tab")));
  // The launchers to show. None means all of them.
  const [wantStores, setStores] = useState(NO_STORES);
  const [wantSelected, setSelected] = useState<string[]>([]);
  const [dragging, setDragging] = useState<"games" | number | null>(null);
  const [over, setOver] = useState<Over>(null);
  // Set while a new group is being named: the games that go in it.
  const [naming, setNaming] = useState<string[] | null>(null);
  const [sort, setSort] = useState<Sort>(() => (localStorage.getItem("gridSort") as Sort) || "name");
  const [names, setNames] = useState(() => localStorage.getItem("showNames") === "1");
  const [cover, setCover] = useState(() => coverSize(localStorage.getItem("coverSize")));
  const [dialog, setDialog] = useState<"add" | "settings" | "welcome" | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; of: For } | null>(null);
  // The menu that was open when the mouse was pressed, which closes it.
  const pressedOn = useRef<For["kind"]>(undefined);
  const [toast, setToast] = useState<Toast | null>(null);
  const [page, setPage] = useState<Page>("library");
  const [plugins, setPlugins] = useState<Plugin[]>([]);
  // Errors of plugins' pages, until the plugin is turned off or on or its page opens again.
  const [broken, setBroken] = useState<Record<string, string>>({});
  const [news, setNews] = useState<News | null>(null);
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
  const loadGroups = useCallback(() => api.groups().then(setGroups, fail), [fail]);
  const load = useCallback(
    () => Promise.all([api.library(), api.groups()]).then(([games, groups]) => {
      setGames(games);
      setGroups(groups);
    }, fail),
    [fail],
  );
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
    // Also if it failed, so the message can be seen.
    load().then(() => setReady(true));
    api.status().then(setStatus, fail);
    api.welcome().then((on) => on && setDialog("welcome"), fail);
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

  useEffect(() => {
    const get = () => void api.news().then(setNews, fail);
    get();
    const off = listen("news", get);
    return () => void off.then((f) => f());
  }, [fail]);

  useEffect(() => {
    const get = () => void api.plugins().then(setPlugins, fail);
    get();
    const off = listen("plugins", get);
    return () => void off.then((f) => f());
  }, [fail]);

  const seen = useCallback((game: string, key: string) => {
    // At once, so the dot is gone when going back to the library.
    setNews((n) => n && afterSeeing(n, game, key));
    api.seeNews(game, key).catch(fail);
  }, [fail]);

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
      if (typing || e.defaultPrevented || document.querySelector("dialog")) return;
      if (e.key === "Escape") setSelected([]);
      if (e.ctrlKey && e.key === "z" && toast?.undo) {
        toast.undo();
        setToast(null);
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
  }, [toast]);

  const all = games ?? [];
  const playing = status?.playing ?? NOTHING;
  const now = live(all, playing);
  // Nothing to show yet, but the first scan isn't done.
  const looking = !all.length && (status?.scanning || status?.lastScan === null);
  const stateOf = (g: Game): State =>
    playing.some((p) => p.id === g.id) ? "running" : status?.client.includes(g.id) ? "client" : undefined;
  const stores = useMemo(() => {
    const n = new Map<string, number>();
    for (const g of all) n.set(g.store, (n.get(g.store) ?? 0) + 1);
    return [...n].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  }, [all]);
  // The last game of a launcher can go while it's chosen.
  const chosen = useMemo(() => wantStores.filter((s) => stores.some(([has]) => has === s)), [wantStores, stores]);
  const unread = useMemo(() => unreadPatches(news), [news]);
  const favorites = all.filter((g) => g.favorite).length;
  const tab = openTab(wantTab, groups, all);
  const members = useMemo(() => inTab(tab, groups, all), [tab, groups, all]);
  const shown = useMemo(() => {
    const q = plain(query);
    return members
      .filter((g) => (!chosen.length || chosen.includes(g.store)) && plain(g.name).includes(q))
      .sort(sort === "recent" ? byRecent(playing) : ORDER[sort]);
  }, [members, query, chosen, sort, playing]);
  // Only what can be seen counts as selected.
  const selected = shown.filter((g) => wantSelected.includes(g.id)).map((g) => g.id);
  const tabs: GroupTab[] = groups.map((g) => ({ id: g.id, name: g.name, count: inTab(g.id, groups, all).length }));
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
  const browsing = !query && tab === "all";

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
    // One of several selected games stands for all of them.
    const ids = selected.includes(g.id) ? selected : [g.id];
    if (ids !== selected) setSelected([]);
    menuFor(e, { kind: "games", ids });
  }

  function menuFor(e: MouseEvent<HTMLElement>, of: For) {
    e.preventDefault();
    e.stopPropagation();
    const r = e.currentTarget.getBoundingClientRect();
    // The menu key reports no useful position.
    const mouse = e.clientX > 0 && e.button === 2;
    setMenu({ x: mouse ? e.clientX : r.left + 16, y: mouse ? e.clientY : r.top + 16, of });
  }

  /** Below a button. Pressing it again only closes the menu. */
  function menuUnder(e: MouseEvent<HTMLElement>, of: For) {
    const r = e.currentTarget.getBoundingClientRect();
    // `detail` is 0 for the keyboard, which has no press.
    if (e.detail && pressedOn.current === of.kind) return;
    setMenu({ x: r.left, y: r.bottom + 6, of });
  }

  function openTabNow(t: Tab) {
    setWantTab(t);
    setSelected([]);
    localStorage.setItem("tab", String(t));
  }

  const many = (ids: string[]) => (ids.length === 1 ? all.find((g) => g.id === ids[0])?.name ?? "1 game" : `${ids.length} games`);

  const createGroup = (name: string, ids: string[]) =>
    api.addGroup(name, ids).then(() => {
      setSelected([]);
      return loadGroups();
    }).then(() => true, (e) => (fail(e), false));

  function dropInGroup(id: number, ids: string[]) {
    const group = groups.find((g) => g.id === id)!;
    const text = checked(group, ids) === true ? "is already in" : "added to";
    api.setInGroup(id, ids, true).then(() => {
      setSelected([]);
      setToast({ text: ids.length > 1 && text === "is already in" ? `${many(ids)} are already in ${group.name}` : `${many(ids)} ${text} ${group.name}` });
      return loadGroups();
    }).catch(fail);
  }

  function reorder(order: number[]) {
    // Shown at once, so the group doesn't jump back for a moment.
    setGroups((all) => order.flatMap((id) => all.find((g) => g.id === id) ?? []));
    api.orderGroups(order).catch(fail).then(loadGroups);
  }

  function deleteGroup(group: Group) {
    const order = groups.map((g) => g.id);
    api.deleteGroup(group.id).then(loadGroups).then(() => {
      setToast({ text: `Deleted ${group.name}. Its games are still in your library.`, undo: () => void api.restoreGroup(group, order).then(loadGroups, fail) });
      // Its button is gone, so the keyboard goes on from the start of the row.
      if (document.activeElement === document.body) document.querySelector<HTMLElement>(".groups button")?.focus();
    }, fail);
  }

  function dragGame(e: PointerEvent, g: Game) {
    const ids = selected.includes(g.id) ? selected : [g.id];
    drag(e, many(ids), {
      start: () => setDragging("games"),
      over: setOver,
      end: (o) => {
        setDragging(null);
        setOver(null);
        if (o?.drop === "new") setNaming(ids);
        if (o?.drop.startsWith("group:")) dropInGroup(Number(o.drop.slice(6)), ids);
      },
    });
  }

  function dragGroup(e: PointerEvent, g: GroupTab) {
    drag(e, g.name, {
      start: () => setDragging(g.id),
      over: setOver,
      end: (o) => {
        setDragging(null);
        setOver(null);
        if (o?.drop.startsWith("group:")) reorder(moved(groups.map((x) => x.id), g.id, Number(o.drop.slice(6)), o.after));
      },
    });
  }

  function groupChecks(ids: string[]): MenuItem[] {
    return [
      ...groups.map((g) => ({
        label: g.name,
        checked: checked(g, ids),
        run: () => void api.setInGroup(g.id, ids, checked(g, ids) !== true).then(loadGroups, fail),
      })),
      { label: "New group...", ask: { save: (name) => createGroup(name, ids) } },
    ];
  }

  /** Null once what it was for is gone. */
  function menuItems(of: For): [title: string, items: MenuItem[]] | null {
    if (of.kind === "groups") return ["Add to group", groupChecks(of.ids)];
    if (of.kind === "games") {
      const add = { label: "Add to group", items: groupChecks(of.ids) };
      if (of.ids.length > 1) return [many(of.ids), [add, { label: "Clear selection", run: () => setSelected([]) }]];
      const g = all.find((g) => g.id === of.ids[0]);
      // Already open, so there is nothing to start.
      const start = g && !stateOf(g) ? [{ label: playLabel(g, undefined), run: () => play(g) }] : [];
      return g ? [g.name, [...start, add, ...actionsFor(g)]] : null;
    }
    if (of.kind === "launchers") {
      return ["Launchers", stores.map(([s, n]) => ({
        label: s,
        note: n,
        checked: chosen.includes(s),
        run: () => setStores(chosen.includes(s) ? chosen.filter((c) => c !== s) : [...chosen, s]),
      }))];
    }
    if (of.kind === "more") {
      return ["More groups", tabs.filter((g) => of.ids.includes(g.id)).map((g) => ({
        label: g.name,
        note: g.count || undefined,
        run: () => openTabNow(g.id),
        context: (e) => menuFor(e, { kind: "group", id: g.id }),
      }))];
    }
    const i = groups.findIndex((g) => g.id === of.id);
    if (i < 0) return null;
    const [group, order] = [groups[i], groups.map((g) => g.id)];
    return [group.name, [
      { label: "Rename", ask: { value: group.name, save: (name) => api.renameGroup(group.id, name).then(loadGroups).then(() => true, (e) => (fail(e), false)) } },
      ...(i > 0 ? [{ label: "Move left", run: () => reorder(moved(order, group.id, order[i - 1], false)) }] : []),
      ...(i < groups.length - 1 ? [{ label: "Move right", run: () => reorder(moved(order, group.id, order[i + 1], true)) }] : []),
      { label: "Delete", run: () => deleteGroup(group) },
    ]];
  }
  const working = plugins.filter((p) => p.state === "on");
  // One that stopped working leads to its error.
  const plugin = typeof page === "object" ? working.find((p) => p.id === page.plugin) : undefined;
  const builtIn = typeof page === "object" ? (plugin ? null : "plugins") : page;
  const mend = (id: string) => setBroken(({ [id]: _, ...rest }) => rest);
  const menuNow = menu && menuItems(menu.of);

  return (
    <>
      <Loading ready={ready} />
      <header className="top">
        <div className="brand"><img src={pug} alt="" draggable={false} /><span>PugPlay</span></div>
        <nav>
          {(["library", "news", "storage", "plugins"] as const).map((p) => (
            <button
              key={p}
              aria-current={builtIn === p ? "page" : undefined}
              onClick={() => {
                setPage(p);
                setOpenId(null);
              }}
            >
              {PAGES[p]}
            </button>
          ))}
          {working.map((p) => (
            <button
              key={`plugin ${p.id}`}
              aria-current={plugin === p ? "page" : undefined}
              onClick={() => {
                if (plugin !== p) mend(p.id);
                setPage({ plugin: p.id });
                setOpenId(null);
              }}
            >
              {p.manifest!.name}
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

      {page === "news" && news && (
        <main inert={!!opened}>
          <NewsPage news={news} games={all} onSeen={seen} onError={fail} />
        </main>
      )}
      {page === "storage" && (
        <main inert={!!opened}>
          <Storage games={all} onOpen={(g) => setOpenId(g.id)} onError={fail} />
        </main>
      )}
      {builtIn === "plugins" && (
        <main inert={!!opened}>
          <PluginsPage plugins={plugins} broken={broken} onTurn={mend} onError={fail} />
        </main>
      )}
      {plugin && (
        <main inert={!!opened}>
          <PluginPage
            key={plugin.id}
            manifest={plugin.manifest!}
            onBroken={(error) => setBroken((b) => ({ ...b, [plugin.id]: error }))}
            onError={fail}
          />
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
            busy={!!(menu || dragging !== null || dialog || choosing || coverFor || opened)}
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
          <div className="bar" onPointerDownCapture={() => (pressedOn.current = menu?.of.kind)}>
            <Groups
              tab={tab}
              all={all.length}
              favorites={favorites}
              groups={tabs}
              dragging={dragging}
              over={over}
              naming={naming !== null}
              onTab={openTabNow}
              onMenu={(e, id) => menuFor(e, { kind: "group", id })}
              onMore={(e, hidden) => menuUnder(e, { kind: "more", ids: hidden.map((g) => g.id) })}
              onDrag={dragGroup}
              onNaming={(on) => setNaming(on ? [] : null)}
              onCreate={(name) => createGroup(name, naming ?? [])}
            />
            <div className="filter">
              {chosen.length > 0 && <button className="icon" aria-label="Clear the launcher filter" title="Clear filter" onClick={() => setStores(NO_STORES)}><Close /></button>}
              <button
                className={chosen.length ? "icon on" : "icon"}
                aria-label={chosen.length ? `Filter by launcher, showing ${chosen.join(", ")}` : "Filter by launcher"}
                title={chosen.length ? `Showing ${chosen.join(", ")}` : "Filter by launcher"}
                aria-haspopup="menu"
                aria-expanded={menu?.of.kind === "launchers"}
                onClick={(e) => menuUnder(e, { kind: "launchers" })}
              >
                <Funnel />
              </button>
            </div>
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
                unread={g.favorite && unread.has(g.id)}
                selected={selected.includes(g.id)}
                onOpen={() => {
                  setSelected([]);
                  setOpenId(g.id);
                }}
                onPlay={() => play(g)}
                onMenu={(e) => openMenu(e, g)}
                onSelect={() => setSelected(selected.includes(g.id) ? selected.filter((id) => id !== g.id) : [...selected, g.id])}
                onDrag={(e) => dragGame(e, g)}
              />
            ))}
          </div>
          {games && shown.length === 0 && (typeof tab === "number" && !members.length ? <p className="empty">Drag games here</p> : (
            <div className="empty">
              <img src={pug} alt="" />
              <p>{query ? `Nothing here matches "${query}"` : chosen.length ? `Nothing here from ${chosen.join(" or ")}` : looking ? "Looking for your games" : "No games found yet"}</p>
              {!all.length && !looking && !query && !chosen.length && <p>Games you install show up by themselves. For anything else, choose its program.</p>}
              {chosen.length > 0
                ? <button className="quiet" onClick={() => setStores(NO_STORES)}>Clear filter</button>
                : !looking && <button className="quiet" onClick={() => setDialog("add")}>Add a game</button>}
            </div>
          ))}
        </section>
      </main>
      {opened && (
        <GamePage
          key={opened.id}
          game={opened}
          back={PAGES[builtIn ?? "library"]}
          onFolder={() => void chooseFolder(opened.id, opened.name).catch(fail)}
          state={stateOf(opened)}
          since={now.find((l) => l.game.id === opened.id)?.since}
          actions={[
            {
              label: "Add to group",
              run: () => {
                const r = document.activeElement!.getBoundingClientRect();
                setMenu({ x: r.left, y: r.bottom + 6, of: { kind: "groups", ids: [opened.id] } });
              },
            },
            ...actionsFor(opened),
          ]}
          news={news}
          onSeen={seen}
          onPlay={() => play(opened)}
          onClose={closePage}
          onError={fail}
        />
      )}

      {menu && menuNow && <Menu key={JSON.stringify(menu.of)} x={menu.x} y={menu.y} title={menuNow[0]} items={menuNow[1]} onClose={closeMenu} />}
      {dialog === "welcome" && ready && <Welcome onClose={() => setDialog(null)} onError={fail} />}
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
        cover={cover}
        onCover={(size) => {
          setCover(size);
          localStorage.setItem("coverSize", String(size));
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
