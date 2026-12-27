import { useEffect, useState } from "react";
import { ago, api, bytes, coverUrl, isMinecraft, type Drive, type Game } from "./api";

export function Storage({ games, onOpen, onError }: {
  games: Game[];
  onOpen: (g: Game) => void;
  onError: (e: unknown) => void;
}) {
  const [info, setInfo] = useState<[number, Drive[]] | null>(null);
  // `games` is new whenever a size arrives.
  useEffect(() => void api.storage().then(setInfo, onError), [games, onError]);

  const known = games.filter((g) => g.size !== null).sort((a, b) => b.size! - a.size!);
  const biggest = known[0]?.size ?? 1;
  const list = (state: Game["sizeState"]) => games.filter((g) => g.sizeState === state).map((g) => g.name).join(", ");
  const [calculating, unknown, ask] = [list("calculating"), list("unknown"), list("ask")];
  if (!info) return null;
  const [total, drives] = info;

  return (
    <div className="storage">
      <h1>Storage</h1>
      <div className="space">
        <div className="used">
          <strong>{total ? bytes(total) : "Calculating..."}</strong>
          <p>used by {known.length} {known.length === 1 ? "game" : "games"}</p>
        </div>
        <ul className="drives">
          {drives.map((d) => (
            <li key={d.name}>
              <p><b>{d.name}</b> {d.label}</p>
              <span className="meter"><i style={{ width: `${((d.total - d.free) / d.total) * 100}%` }} /></span>
              <p><b>{bytes(d.free)} free</b> of {bytes(d.total)}</p>
            </li>
          ))}
        </ul>
      </div>

      <h2>Biggest games</h2>
      <ol className="biggest">
        {known.map((g) => (
          <li key={g.id}>
            <button onClick={() => onOpen(g)}>
              <span className="thumb">{g.cover && <img src={coverUrl(g.cover)} alt="" loading="lazy" decoding="async" />}</span>
              <span className="title">
                <b>{g.name}</b>
                <span className="meter"><i style={{ width: `${(g.size! / biggest) * 100}%` }} /></span>
              </span>
              <span className="when">{g.lastPlayed ? ago(g.lastPlayed) : "Not recorded yet"}</span>
              <span className="size">
                {bytes(g.size!)}
                {isMinecraft(g) && <small>includes worlds and modpacks</small>}
              </span>
            </button>
          </li>
        ))}
      </ol>
      {calculating && <p className="muted">Calculating: {calculating}</p>}
      {unknown && <p className="muted">Unknown size: {unknown}</p>}
      {ask && <p className="muted">Needs you to choose its folder: {ask}</p>}
    </div>
  );
}
