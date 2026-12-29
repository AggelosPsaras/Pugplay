import { useEffect, useRef, useState } from "react";
import { ago, bytes, coverUrl, duration, isMinecraft, isRoblox, type Game } from "./api";
import { Back, Play } from "./Icons";
import type { MenuItem } from "./Menu";
import type { News } from "./news";
import { GameNews } from "./NewsPage";
import { playLabel, type State } from "./now";
import { RobloxGames } from "./RobloxGames";
import { Timer } from "./Timer";

/** One game's page. Nothing starts until Play is pressed. */
export function GamePage({ game: g, back, state, since, actions, news, onSeen, onPlay, onFolder, onClose, onError }: {
  game: Game;
  back: string;
  /** Set when it is open already, so starting it again is blocked. */
  state: State;
  since?: number;
  actions: MenuItem[];
  news: News | null;
  onSeen: (game: string, key: string) => void;
  onPlay: () => void;
  onFolder: () => void;
  onClose: () => void;
  onError: (e: unknown) => void;
}) {
  const page = useRef<HTMLDivElement>(null);
  const [starting, setStarting] = useState(false);

  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    page.current!.focus();
    return () => before?.focus({ preventScroll: true });
  }, []);

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      // Escape closes a menu or dialog first.
      if (e.key === "Escape" && !e.defaultPrevented && !document.querySelector("dialog[open], .menu")) onClose();
    };
    const mouse = (e: MouseEvent) => {
      if (e.button === 3) onClose();
    };
    addEventListener("keydown", key);
    addEventListener("mouseup", mouse);
    return () => {
      removeEventListener("keydown", key);
      removeEventListener("mouseup", mouse);
    };
  }, [onClose]);

  useEffect(() => {
    if (!starting) return;
    const t = setTimeout(() => setStarting(false), 4000);
    return () => clearTimeout(t);
  }, [starting]);

  const name = g.name;
  const unchosen = isMinecraft(g) && !g.launcher;
  const from = isMinecraft(g)
    ? unchosen ? "Java and Bedrock" : `Opens with ${g.launcher}`
    : g.store === "Manual" ? "Added by you" : `From ${g.launcher}`;
  return (
    <div className="page" ref={page} tabIndex={-1} role="region" aria-label={g.name}>
      <button className="back" onClick={onClose}><Back />{back}</button>
      <div className="game">
        <div className="face">
          {g.cover ? <img src={coverUrl(g.cover)} alt="" draggable={false} /> : <span className="name">{name}</span>}
        </div>
        <div className="about">
          <h1>{name}</h1>
          <p className="from">{from}</p>
          <div className="start">
            <button className="play" disabled={starting || !!state} onClick={() => { setStarting(true); onPlay(); }}>
              <Play />
              {playLabel(g, state, starting)}
            </button>
            {since !== undefined && <span className="on"><Timer since={since} /> this session</span>}
            {state === "client" && <span className="on">Time counts once a match starts</span>}
          </div>
          {!g.direct && !unchosen && <p className="hint">This one can't be started from here. Press play in {g.launcher} once it opens.</p>}
          <dl>
            {duration(g.played) && <div><dt>Played</dt><dd>{duration(g.played)}</dd></div>}
            {g.lastPlayed > 0 && <div><dt>Last played</dt><dd>{ago(g.lastPlayed)}</dd></div>}
            <div>
              <dt>Size</dt>
              <dd>
                {g.size !== null && bytes(g.size)}
                {g.sizeState === "calculating" && "Calculating..."}
                {g.sizeState === "unknown" && "Unknown"}
                {g.sizeState === "ask" && <button className="link" onClick={onFolder}>Choose game folder</button>}
              </dd>
              {isMinecraft(g) && <small>includes worlds and modpacks</small>}
              {g.sizeState === "ask" && <small>its program is in a shared folder</small>}
            </div>
          </dl>
          <div className="actions">
            {actions.map((a) => <button key={a.label} className="quiet" onClick={a.run}>{a.label}</button>)}
          </div>
        </div>
      </div>
      {news && <GameNews news={news} game={g} onSeen={onSeen} onError={onError} />}
      {isRoblox(g) && <RobloxGames roblox={g} onError={onError} />}
    </div>
  );
}
