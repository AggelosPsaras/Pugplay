import { useEffect, useState } from "react";
import { ago, api, coverUrl, duration, type Game, type RobloxGame } from "./api";

/** Time in each Roblox game, on Roblox's page. */
export function RobloxGames({ roblox, onError }: { roblox: Game; onError: (e: unknown) => void }) {
  const [games, setGames] = useState<RobloxGame[] | null>(null);
  // The one whose Delete was pressed once.
  const [asking, setAsking] = useState<number | null>(null);
  const load = () => api.robloxGames().then(setGames, onError);
  // `roblox` is new whenever the library is read again, such as after playing.
  useEffect(() => void load(), [roblox]);
  if (!games) return null;

  const remove = (id: number) => {
    setAsking(null);
    api.deleteRobloxGame(id).then(load, onError);
  };
  return (
    <section className="inside">
      <h2>Roblox games</h2>
      <p className="muted">
        {games.length === 0 && "Games you play from now on show up here. "}
        Time in the Roblox menu, or from before games were counted separately, is only in the total.
      </p>
      <ul>
        {games.map((g) => {
          const name = g.name ?? "Name not found yet";
          return (
            <li key={g.id}>
              <span className="square">{g.icon && <img src={coverUrl(g.icon)} alt="" loading="lazy" decoding="async" />}</span>
              <b className={g.name ? undefined : "muted"} title={name}>{name}</b>
              {asking === g.id ? (
                <span className="ask">
                  Delete its hours?
                  <button className="quiet" onClick={() => remove(g.id)}>Delete</button>
                  <button className="quiet" autoFocus onClick={() => setAsking(null)}>Keep</button>
                </span>
              ) : (
                <>
                  <span className="when">{ago(g.lastPlayed)}</span>
                  <span className="hours">{duration(g.played) || "Under 1 min"}</span>
                  <button className="quiet" aria-label={`Delete ${name}`} onClick={() => setAsking(g.id)}>Delete</button>
                </>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}
