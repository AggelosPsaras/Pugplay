import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { plain } from "../../src/api";
import { Dialog } from "../../src/Dialogs";
import { Check, Search } from "../../src/Icons";
import type { PageProps } from "../../src/plugins";
import { shown as shownWindow } from "../../src/visible";
import { Backups } from "./Backups";
import {
  chromaName, current, differs, discarded, filtered, find, hasSkins, isDefault, noneChosen, overwritten, pending, reset, skinName,
  type Champion, type Choices, type Filter,
} from "./grid";
import { Picture } from "./Picture";
import "./style.css";

type Status = { state: "closed" | "login" | "select" | "game" | "busy" | "ready" | "error"; account?: number; error?: string };
type Loaded = { account: number; champions: Champion[]; saved: Choices; choices: Choices; sent: Choices };

const EVERY = 4000;
const FILTERS: [Filter, string][] = [["all", "All"], ["skins", "Has skins"], ["none", "No skin chosen"]];

/** Instead of the champions, if none are kept yet. */
const EMPTY: Partial<Record<Status["state"], [string, string]>> = {
  closed: ["League of Legends is closed", "Open it and log in once. Your champions and skins are then kept on this PC, so you can see them any time."],
  login: ["You aren't logged in to League", "Log in, and your champions show up here by themselves."],
  game: ["You're in a game", "Your champions show up here when it's over."],
};
/** Above the champions. */
const NOTE: Partial<Record<Status["state"], string>> = {
  closed: "League is closed. You can choose skins now, and save them when it's open.",
  login: "You aren't logged in to League. You can choose skins now, and save them once you are.",
  select: "You're in champion select. You can choose skins, and save them when it's over.",
  game: "You're in a game. You can choose skins, and save them when it's over.",
  busy: "League is busy with a queue or the end of a game. You can choose skins, and save them after that.",
};

function Skins({ champion: c, choices, saved, call, onChoose, onClose }: {
  champion: Champion;
  choices: Choices;
  saved: Choices;
  call: PageProps["call"];
  onChoose: (skin: number | null) => void;
  onClose: () => void;
}) {
  const now = current(c, choices, saved);
  const at = find(c, now);
  const chromas = at?.skin.chromas ?? [];
  return (
    <Dialog title={c.name} wide onClose={onClose}>
      {now !== undefined && !at && <p className="muted pugskins-gap">League has a skin saved that you don't own. Choose another one here.</p>}
      <div className="options pugskins-skins">
        {c.skins.map((s) => (
          <button key={s.id} className="card" aria-pressed={at?.skin.id === s.id} onClick={() => onChoose(s.id)}>
            <span className="face">
              <Picture path={s.tile} call={call} />
              {at?.skin.id === s.id && <span className="tick"><Check /></span>}
            </span>
            <span className="pugskins-name">{isDefault(c, s.id) ? "Default" : s.name}</span>
          </button>
        ))}
      </div>
      {!hasSkins(c) && <p className="muted pugskins-gap">You don't own other skins for {c.name}.</p>}
      {at && chromas.length > 0 && (
        <>
          <h3>Chromas you own for {isDefault(c, at.skin.id) ? `default ${c.name}` : at.skin.name}</h3>
          <div className="pugskins-chromas">
            <button className="quiet" aria-pressed={!at.chroma} onClick={() => onChoose(at.skin.id)}>No chroma</button>
            {chromas.map((x) => (
              <button key={x.id} className="quiet" aria-pressed={at.chroma?.id === x.id} onClick={() => onChoose(x.id)}>
                <i style={{ background: `linear-gradient(135deg, ${x.colors[0] ?? "#888"} 50%, ${x.colors[1] ?? x.colors[0] ?? "#888"} 50%)` }} />
                {chromaName(at.skin, x)}
              </button>
            ))}
          </div>
        </>
      )}
      {choices[c.id] !== undefined && (
        <button className="link pugskins-gap" onClick={() => onChoose(null)}>Forget my choice and go by League</button>
      )}
    </Dialog>
  );
}

export default function PugSkins({ call, onError }: PageProps) {
  const [status, setStatus] = useState<Status | null>(null);
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [failed, setFailed] = useState("");
  const [loading, setLoading] = useState(false);
  const [filter, setFilter] = useState<Filter>("all");
  const [query, setQuery] = useState("");
  const [open, setOpen] = useState<number | null>(null);
  const [saving, setSaving] = useState(false);
  const [restoring, setRestoring] = useState(false);
  const [resetting, setResetting] = useState(false);
  // What the last save or restore did.
  const [done, setDone] = useState<{ text: string; bad?: boolean } | null>(null);

  useEffect(() => {
    let [gone, timer] = [false, 0];
    const look = async () => {
      clearTimeout(timer);
      if (shownWindow.visible()) {
        const s = await call<Status>("status").catch((e): Status => ({ state: "error", error: String(e) }));
        if (gone) return;
        // The same object again changes nothing on the page.
        setStatus((old) => (JSON.stringify(old) === JSON.stringify(s) ? old : s));
      }
      clearTimeout(timer);
      timer = window.setTimeout(look, EVERY);
    };
    look();
    const off = shownWindow.onChange(() => shownWindow.visible() && look());
    return () => {
      gone = true;
      clearTimeout(timer);
      off();
    };
  }, [call]);

  const turn = useRef(0);
  const load = useCallback(() => {
    const mine = ++turn.current;
    setLoading(true);
    return call<Loaded>("load").then(
      (l) => mine === turn.current && (setLoaded(l), setFailed("")),
      (e) => mine === turn.current && setFailed(String(e)),
    ).finally(() => mine === turn.current && setLoading(false));
  }, [call]);

  const { state, account } = status ?? {};
  // At once what was kept, and then what League says. Without an account it's the last one.
  useEffect(() => {
    call<Loaded | null>("stored", account ?? null).then(
      (kept) => kept && setLoaded((l) => (l && (account === undefined || l.account === account) ? l : kept)),
      onError,
    );
  }, [account, call, onError]);
  // Another account's champions are never shown, not even for a moment.
  const mine = loaded && (account === undefined || loaded.account === account) ? loaded : null;
  // Again after champion select or a game, as League can have saved other skins.
  useEffect(() => {
    // What was saved can be different after a game.
    if (state && state !== "ready") setDone(null);
    if (state === "ready" || ((state === "select" || state === "busy") && !mine)) load();
  }, [state, account]);
  // League can need a moment after logging in.
  useEffect(() => {
    if (!failed || state !== "ready") return;
    const t = setTimeout(load, EVERY);
    return () => clearTimeout(t);
  }, [failed, state, loading, load]);

  function change(what: "choose" | "chooseAll", args: object) {
    const { account } = mine!;
    setDone(null);
    call<Choices>(what, { account, ...args }).then(
      (choices) => setLoaded((l) => l && l.account === account ? { ...l, choices } : l),
      onError,
    );
  }
  const changeAll = (choices: Choices) => change("chooseAll", { choices });

  /** Shows what League has afterwards, however it went. */
  function write(what: "save" | "restore", args: object, text: (n: number) => string) {
    setSaving(true);
    setDone(null);
    call<number>(what, { account: mine!.account, ...args }).then(
      (n) => ({ text: text(n) }),
      (e) => ({ text: String(e), bad: true }),
    ).then(async (d) => {
      await load();
      setDone(d);
      setSaving(false);
    });
  }
  const skins = (n: number) => `${n} ${n === 1 ? "skin" : "skins"}`;

  const choose = (champion: number, skin: number | null) =>
    change("choose", { champion, skin });

  const shown = useMemo(
    () => (mine ? filtered(mine.champions, filter, query, mine.choices, mine.saved, plain) : []),
    [mine, filter, query],
  );
  const opened = mine?.champions.find((c) => c.id === open);
  const waiting = mine ? mine.champions.filter((c) => differs(c, mine.choices, mine.saved)) : [];
  const lost = mine ? waiting.filter((c) => overwritten(c, mine.choices, mine.saved, mine.sent)) : [];
  const empty = state && !mine ? EMPTY[state] : undefined;
  const error = status?.error ?? (state === "ready" ? failed : "");

  return (
    <div className="pugskins">
      <h1>PugSkins</h1>
      {mine && state && NOTE[state] && <p className="failed" role="status">{NOTE[state]}</p>}
      {error && !empty && <p className="failed" role="status">{error}</p>}
      {mine ? (
        <>
          <p className="muted">Choose skins, then save them to League before you queue.</p>
          {done && <p className={done.bad ? "error pugskins-gap" : "on pugskins-gap"} role="status">{done.text}</p>}
          {waiting.length > 0 && (
            <section className="block pugskins-pending" aria-label="Changes that aren't in League yet">
              <div className="row">
                <span>
                  {waiting.length === 1 ? "1 change isn't in League yet" : `${waiting.length} changes aren't in League yet`}
                  {lost.length > 0 && (
                    <small>
                      League has another skin now for {lost.length === 1 ? lost[0].name : `${lost.length} champions`} than you saved. Save to put
                      yours back, or discard to go by League.
                    </small>
                  )}
                </span>
                <span className="ask">
                  <button className="quiet" disabled={saving} onClick={() => changeAll(discarded(mine.champions, mine.choices, mine.saved))}>Discard</button>
                  <button
                    className="primary"
                    disabled={saving || state !== "ready"}
                    onClick={() => write("save", { choices: pending(mine.champions, mine.choices, mine.saved) }, (n) => `Saved ${skins(n)} to League and checked that they're there.`)}
                  >
                    {saving ? "Saving" : "Save to League"}
                  </button>
                </span>
              </div>
              <details>
                <summary>Show changes</summary>
                <ul>
                  {waiting.map((c) => (
                    <li key={c.id}>
                      <button onClick={() => setOpen(c.id)}>
                        <b>{c.name}</b>
                        <span>{skinName(c, mine.saved[c.id])} <span aria-label="becomes">&rarr;</span> {skinName(c, mine.choices[c.id])}</span>
                        {lost.includes(c) && <small>Changed in League</small>}
                      </button>
                    </li>
                  ))}
                </ul>
              </details>
            </section>
          )}
          <div className="bar">
            <label className="search">
              <Search />
              <input
                type="search"
                placeholder="Search champions"
                aria-label="Search champions"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => e.key === "Escape" && setQuery("")}
              />
            </label>
            <div className="choice" role="group" aria-label="Which champions">
              {FILTERS.map(([f, label]) => <button key={f} aria-pressed={filter === f} onClick={() => setFilter(f)}>{label}</button>)}
            </div>
            <span className="muted">{shown.length} of {mine.champions.length}</span>
            <span className="ask pugskins-all">
              <button className="quiet" disabled={saving} title="The default skin for every champion" onClick={() => setResetting(true)}>Reset to default</button>
              <button className="quiet" disabled={saving} onClick={() => setRestoring(true)}>Restore</button>
            </span>
          </div>
          <div className="grid" style={{ "--cover": "132px" } as CSSProperties}>
            {shown.map((c) => {
              const now = current(c, mine.choices, mine.saved);
              const at = find(c, now);
              const about = noneChosen(c, mine.choices, mine.saved) ? "No skin chosen" : skinName(c, now);
              const changed = differs(c, mine.choices, mine.saved);
              return (
                <button key={c.id} className="card" onClick={() => setOpen(c.id)}>
                  <span className="tile">
                    <span className="face"><Picture path={(at?.skin ?? c.skins[0]).tile} call={call} /></span>
                    {changed && <span className="dot" role="img" aria-label="Not in League yet" title="Not in League yet" />}
                  </span>
                  <b className="pugskins-name">{c.name}</b>
                  <small className="pugskins-name" title={about}>{about}</small>
                </button>
              );
            })}
          </div>
          {!shown.length && <p className="empty">{query ? `No champion here matches "${query}"` : filter === "none" ? "Every champion you have skins for has one chosen" : "Nothing here"}</p>}
        </>
      ) : empty ? (
        <div className="empty"><h2>{empty[0]}</h2><p>{empty[1]}</p></div>
      ) : (!status || loading) && <p className="muted" role="status">Loading your champions</p>}
      <p className="muted pugskins-legal">
        PugSkins isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in
        producing or managing Riot Games properties. Riot Games and all associated properties are trademarks or registered trademarks of
        Riot Games, Inc.
      </p>
      {resetting && mine && (
        <Dialog title="Reset to default?" onClose={() => setResetting(false)}>
          <p className="muted">
            Are you sure? This chooses the default skin for every champion, in place of the skins you chose here. League changes only when you
            press Save to League.
          </p>
          <div className="steps-end">
            <button className="quiet" autoFocus onClick={() => setResetting(false)}>No</button>
            <button
              className="primary"
              onClick={() => {
                setResetting(false);
                changeAll(reset(mine.champions, mine.choices, mine.saved));
              }}
            >
              Yes
            </button>
          </div>
        </Dialog>
      )}
      {restoring && mine && (
        <Backups
          account={mine.account}
          ready={state === "ready"}
          call={call}
          onRestore={(backup) => {
            setRestoring(false);
            write("restore", { backup }, (n) => n ? `Restored ${skins(n)} in League and checked that they're there.` : "League already had these skins, so nothing was changed.");
          }}
          onClose={() => setRestoring(false)}
          onError={onError}
        />
      )}
      {opened && mine && (
        <Skins
          key={opened.id}
          champion={opened}
          choices={mine.choices}
          saved={mine.saved}
          call={call}
          onChoose={(skin) => choose(opened.id, skin)}
          onClose={() => setOpen(null)}
        />
      )}
    </div>
  );
}
