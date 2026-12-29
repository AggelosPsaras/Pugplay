import { useEffect, useRef, useState } from "react";
import { ago, api, coverUrl, type Game } from "./api";
import { feed, latest, type News, type NewsItem } from "./news";
import { since } from "./time";
import { whenVisible } from "./visible";

type Seen = (game: string, key: string) => void;

function Item({ item: i, game, onSeen, onError }: { item: NewsItem; game?: Game; onSeen: Seen; onError: (e: unknown) => void }) {
  const row = useRef<HTMLLIElement>(null);
  // Stays marked as new for as long as it is on the page.
  const [fresh] = useState(!i.seen);
  useEffect(() => {
    if (i.seen) return;
    let stop = () => {};
    const o = new IntersectionObserver(([e]) => {
      stop();
      if (e.isIntersecting) stop = whenVisible(() => onSeen(i.game, i.key));
    }, { threshold: 0.6 });
    o.observe(row.current!);
    return () => {
      stop();
      o.disconnect();
    };
  }, [i.seen, i.game, i.key, onSeen]);
  return (
    <li ref={row}>
      <button onClick={() => api.openNews(i.game, i.key).catch(onError)}>
        {game && <span className="thumb">{game.cover && <img src={coverUrl(game.cover)} alt="" loading="lazy" decoding="async" />}</span>}
        <span>
          <b>{i.title}{fresh && <span className="dot" role="img" aria-label="New" />}</b>
          <small title={new Date(i.date * 1000).toLocaleString()}>
            {[game?.name, i.source, ago(i.date), i.patch && "Patch"].filter(Boolean).join(" · ")}
          </small>
          {i.excerpt && <p>{i.excerpt}</p>}
        </span>
      </button>
    </li>
  );
}

/** One feed for all favorites. */
export function NewsPage({ news, games, onSeen, onError }: {
  news: News;
  games: Game[];
  onSeen: Seen;
  onError: (e: unknown) => void;
}) {
  const [only, setOnly] = useState("");
  const [patches, setPatches] = useState(() => localStorage.getItem("newsPatches") === "1");
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    setNow(Date.now());
    const t = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(t);
  }, [news]);

  const favorites = games.filter((g) => g.favorite).sort((a, b) => a.name.localeCompare(b.name));
  const covered = favorites.filter((g) => news.covered.includes(g.id));
  const without = favorites.filter((g) => !news.covered.includes(g.id));
  // The chosen game can stop being a favorite.
  const chosen = covered.filter((g) => g.id === only);
  const shown = chosen.length ? chosen : covered;
  const items = feed(news, shown, patches);
  const checks = news.checks.filter((c) => shown.some((g) => g.id === c.game));
  const updated = checks.length ? Math.min(...checks.map((c) => c.ok)) : 0;
  const name = (id: string) => games.find((g) => g.id === id)!.name;

  return (
    <div className="news">
      <h1>News</h1>
      {!favorites.length && <p className="muted">Right-click a game and add it to favorites to see its news here.</p>}
      {covered.length > 0 && (
        <div className="news-bar">
          <select aria-label="Game" value={chosen[0]?.id ?? ""} onChange={(e) => setOnly(e.target.value)}>
            <option value="">All favorites</option>
            {covered.map((g) => <option key={g.id} value={g.id}>{g.name}</option>)}
          </select>
          <div className="choice" role="group" aria-label="What to show">
            {([[false, "All news"], [true, "Patches only"]] as const).map(([v, label]) => (
              <button
                key={label}
                aria-pressed={patches === v}
                onClick={() => {
                  setPatches(v);
                  localStorage.setItem("newsPatches", v ? "1" : "0");
                }}
              >
                {label}
              </button>
            ))}
          </div>
          <p role="status">{news.waiting ? "Will refresh when your game closes" : updated > 0 ? `Updated ${since(updated, now)}` : ""}</p>
          <button className="quiet" disabled={news.refreshing || news.waiting} onClick={() => void api.refreshNews().catch(onError)}>
            {news.refreshing ? "Refreshing" : "Refresh"}
          </button>
        </div>
      )}
      {checks.filter((c) => c.error).map((c) => (
        <p key={c.game} className="failed">
          Couldn't update {name(c.game)} ({c.error}). {c.ok ? `Last updated ${since(c.ok, now)}.` : ""}
        </p>
      ))}
      <ul className="items">
        {items.map((i) => <Item key={`${i.game} ${i.key}`} item={i} game={games.find((g) => g.id === i.game)} onSeen={onSeen} onError={onError} />)}
      </ul>
      {covered.length > 0 && !items.length && (
        <p className="muted">{news.refreshing ? "Looking for news" : patches ? "No patches found." : "No news yet."}</p>
      )}
      {without.length > 0 && <p className="muted">No news source yet for {without.map((g) => g.name).join(", ")}.</p>}
    </div>
  );
}

/** The latest few items, on a game's own page. */
export function GameNews({ news, game, onSeen, onError }: { news: News; game: Game; onSeen: Seen; onError: (e: unknown) => void }) {
  const has = news.covered.includes(game.id);
  useEffect(() => {
    if (has) api.wantNews(game.id).catch(onError);
  }, [has, game.id, onError]);
  // Chosen once, so seeing a patch doesn't make it leave.
  const kept = useRef<string[]>([]);
  const check = news.checks.find((c) => c.game === game.id);
  const at = useRef<number | undefined>(undefined);
  if (at.current !== check?.ok || !kept.current.length) {
    at.current = check?.ok;
    kept.current = latest(news, game.id).map((i) => i.key);
  }
  const items = news.items.filter((i) => i.game === game.id && kept.current.includes(i.key));
  if (!has || (!items.length && !check?.error)) return null;
  return (
    <section className="inside">
      <h2>Latest news</h2>
      {check?.error && <p className="failed">Couldn't update ({check.error}). {check.ok ? `Last updated ${since(check.ok, Date.now())}.` : ""}</p>}
      <ul className="items one">
        {items.map((i) => <Item key={i.key} item={i} onSeen={onSeen} onError={onError} />)}
      </ul>
    </section>
  );
}
