import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { api, coverUrl, type Game } from "./api";
import { clock, whileVisible, type Live, type Window } from "./now";

// Asked of the app, because the page counts as visible even when minimised.
let visible = true;
const waiting = new Set<() => void>();
const set = (v: boolean) => {
  visible = v;
  for (const f of waiting) f();
};
const ready = listen<boolean>("visible", (e) => set(e.payload));
ready.then(api.visible).then(set, () => {});
const shown: Window = {
  visible: () => visible,
  onChange: (f) => {
    waiting.add(f);
    return () => waiting.delete(f);
  },
};

export function Timer({ since }: { since: number }) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => whileVisible(() => setNow(Date.now()), shown), []);
  return <span className="timer">{clock(since, now)}</span>;
}

/** Opens a game's page. It never starts anything. */
export function NowPlaying({ games, onOpen }: { games: Live[]; onOpen: (g: Game) => void }) {
  const [{ game: g, since }, ...others] = games;
  const art = g.customCover ? g.cover : (g.banner ?? g.cover);
  return (
    <section>
      <h1>Now playing</h1>
      <button className={art ? "playing" : "playing plain"} title={g.name} onClick={() => onOpen(g)}>
        {art && <span className="face"><img src={coverUrl(art)} alt="" decoding="async" draggable={false} /></span>}
        <span className="what"><b>{g.name}</b>{g.store}</span>
        <span className="session"><Timer since={since} />this session</span>
      </button>
      {others.length > 0 && (
        <div className="also">
          {others.map(({ game, since }) => (
            <button key={game.id} title={game.name} onClick={() => onOpen(game)}>
              <span className="thumb">{game.cover && <img src={coverUrl(game.cover)} alt="" decoding="async" />}</span>
              <span className="what"><b>{game.name}</b>{game.store}</span>
              <Timer since={since} />
            </button>
          ))}
        </div>
      )}
    </section>
  );
}
