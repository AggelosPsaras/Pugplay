import { useEffect, useState } from "react";
import { ago, api, bytes, coverUrl, isMinecraft, type Drive, type Game } from "./api";
import { onDrive, type Folders } from "./drives";

export function Storage({ games, onOpen, onError }: {
  games: Game[];
  onOpen: (g: Game) => void;
  onError: (e: unknown) => void;
}) {
  const [info, setInfo] = useState<[number, Drive[], Folders] | null>(null);
  const [chosen, setChosen] = useState<string | null>(null);
  // `games` is new whenever a size arrives.
  useEffect(() => void api.storage().then(setInfo, onError), [games, onError]);

  if (!info) return null;
  const [total, drives, folders] = info;
  // A drive can be unplugged while it's chosen.
  const drive = drives.find((d) => d.name === chosen)?.name;
  const known = games.filter((g) => g.size !== null).sort((a, b) => b.size! - a.size!);
  const here = games.filter((g) => !drive || onDrive(folders[g.id], drive));
  const shown = known.filter((g) => here.includes(g));
  const biggest = shown[0]?.size ?? 1;
  const list = (state: Game["sizeState"]) => here.filter((g) => g.sizeState === state).map((g) => g.name).join(", ");
  const [calculating, unknown, ask] = [list("calculating"), list("unknown"), list("ask")];
  const count = (n: number) => `${n} ${n === 1 ? "game" : "games"}`;

  return (
    <div className="storage">
      <h1>Storage</h1>
      <div className="space">
        <div className="used">
          <strong>{total ? bytes(total) : "Calculating..."}</strong>
          <p>used by {count(known.length)}</p>
        </div>
        <ul className="drives">
          {drives.map((d) => {
            const n = known.filter((g) => onDrive(folders[g.id], d.name)).length;
            return (
              <li key={d.name}>
                <button aria-pressed={d.name === drive} onClick={() => setChosen(d.name === drive ? null : d.name)}>
                  <span><b>{d.name}</b> {d.label}</span>
                  <span className="meter"><i style={{ width: `${((d.total - d.free) / d.total) * 100}%` }} /></span>
                  <span><b>{bytes(d.free)} free</b> of {bytes(d.total)}</span>
                  <span>{n ? `${count(n)}, ${bytes(d.used)}` : "No games"}</span>
                </button>
              </li>
            );
          })}
        </ul>
      </div>

      <div className="list-head">
        <h2>{drive ? `Games on ${drive}` : "Biggest games"}</h2>
        {drive && <button className="link" onClick={() => setChosen(null)}>Show all drives</button>}
      </div>
      {drive && !here.length && <p className="muted">No games here.</p>}
      <ol className="biggest">
        {shown.map((g) => {
          const at = folders[g.id] ?? [];
          // The one on the chosen drive first.
          const first = (drive && at.find((f) => onDrive([f], drive))) || at[0];
          return (
            <li key={g.id}>
              <button className="to-game" onClick={() => onOpen(g)}>
                <span className="thumb">{g.cover && <img src={coverUrl(g.cover)} alt="" loading="lazy" decoding="async" />}</span>
                <span className="title">
                  <b>{g.name}</b>
                  <span className="meter"><i style={{ width: `${(g.size! / biggest) * 100}%` }} /></span>
                </span>
              </button>
              <span className="when">{ago(g.lastPlayed)}</span>
              {first ? (
                <button className="where" title={`Open ${first}`} onClick={() => api.openPlace(g.id, first).catch(onError)}>
                  <span>{first}</span>
                  {at.length > 1 && <small>and {at.length - 1} more</small>}
                </button>
              ) : <span />}
              <span className="size">
                {bytes(g.size!)}
                {isMinecraft(g) && <small>includes worlds and modpacks</small>}
              </span>
            </li>
          );
        })}
      </ol>
      {calculating && <p className="muted">Calculating: {calculating}</p>}
      {unknown && <p className="muted">Unknown size: {unknown}</p>}
      {ask && <p className="muted">Needs you to choose its folder: {ask}</p>}
    </div>
  );
}
