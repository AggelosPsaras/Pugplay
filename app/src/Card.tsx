import type { MouseEvent } from "react";
import { coverUrl, duration, sizeText, type Game } from "./api";
import { Play } from "./Icons";
import { playLabel, type State } from "./now";

/** A cover. Its details and Play button appear on hover or keyboard focus. */
export function Card({ game: g, named, bySize, state, onOpen, onPlay, onMenu }: {
  game: Game;
  named: boolean;
  bySize: boolean;
  state: State;
  onOpen: () => void;
  onPlay: () => void;
  onMenu: (e: MouseEvent<HTMLElement>) => void;
}) {
  const fact = bySize ? (g.sizeState === "ask" ? "Unknown" : sizeText(g)) : duration(g.played);
  return (
    <div className="card" title={g.name} onContextMenu={onMenu}>
      <div className="tile">
        <button className="face" aria-label={g.name} onClick={onOpen}>
          {g.cover ? (
            <img src={coverUrl(g.cover)} alt="" loading="lazy" decoding="async" draggable={false} />
          ) : (
            <span className={g.name.length > 26 ? "name long" : "name"}>{g.name}</span>
          )}
          {state && <span className={`now ${state}`}>{state === "running" ? "Running" : "Client open"}</span>}
        </button>
        <div className="over">
          {g.cover && <b>{g.name}</b>}
          <small><span>{g.store}</span>{fact && <span>{fact}</span>}</small>
          <button className="go" disabled={!!state} aria-label={`${playLabel(g, state)}: ${g.name}`} onClick={onPlay}>
            <Play /><span>{playLabel(g, state)}</span>
          </button>
        </div>
      </div>
      {named && g.cover && <p>{g.name}</p>}
    </div>
  );
}
