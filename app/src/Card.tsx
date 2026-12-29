import type { MouseEvent, PointerEvent } from "react";
import { coverUrl, duration, sizeText, type Game } from "./api";
import { Check, Play } from "./Icons";
import { playLabel, type State } from "./now";

/** A cover. Its details and Play button appear on hover or keyboard focus. Ctrl+click or Ctrl+Space selects it. */
export function Card({ game: g, named, bySize, state, unread, selected, onOpen, onPlay, onMenu, onSelect, onDrag }: {
  game: Game;
  named: boolean;
  bySize: boolean;
  state: State;
  /** There is a patch the player hasn't seen. */
  unread: boolean;
  selected: boolean;
  onOpen: () => void;
  onPlay: () => void;
  onMenu: (e: MouseEvent<HTMLElement>) => void;
  onSelect: () => void;
  onDrag: (e: PointerEvent) => void;
}) {
  const fact = bySize ? (g.sizeState === "ask" ? "Unknown" : sizeText(g)) : duration(g.played);
  return (
    <div className="card" title={g.name} onContextMenu={onMenu}>
      <div
        className={selected ? "tile selected" : "tile"}
        // Before the buttons inside, so selecting never starts a game.
        onClickCapture={(e) => {
          if (!e.ctrlKey) return;
          e.stopPropagation();
          onSelect();
        }}
        onKeyDown={(e) => {
          if (!e.ctrlKey || e.key !== " ") return;
          e.preventDefault();
          onSelect();
        }}
      >
        <button className="face" aria-label={unread ? `${g.name}, new patch` : g.name} aria-pressed={selected || undefined} onClick={onOpen} onPointerDown={onDrag}>
          {g.cover ? (
            <img src={coverUrl(g.cover)} alt="" loading="lazy" decoding="async" draggable={false} />
          ) : (
            <span className={g.name.length > 26 ? "name long" : "name"}>{g.name}</span>
          )}
          {state && <span className={`now ${state}`}>{state === "running" ? "Running" : "Client open"}</span>}
          {unread && !selected && <span className="dot" title="New patch" />}
          {selected && <span className="tick"><Check /></span>}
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
