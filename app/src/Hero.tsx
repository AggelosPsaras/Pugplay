import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type CSSProperties, type MouseEvent } from "react";
import { ago, coverUrl, duration, type Game } from "./api";
import { darkLogo, mainColour, tint } from "./colour";
import { Play } from "./Icons";
import { playLabel, type State } from "./now";
import { EVERY, FADE, meant, nextAfter, rotation } from "./rotate";
import { Timer } from "./Timer";
import { shown } from "./visible";

/** A loaded picture. Holding on to `img` keeps it decoded, so it appears without a flash. */
type Picture = { img: HTMLImageElement; tint: string; dark: boolean };
const pictures = new Map<string, Promise<Picture | null>>();

async function load(file: string): Promise<Picture | null> {
  try {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.src = coverUrl(file);
    await img.decode();
    const c = document.createElement("canvas");
    c.width = 64;
    c.height = 32;
    const x = c.getContext("2d", { willReadFrequently: true })!;
    x.drawImage(img, 0, 0, 64, 32);
    const pixels = x.getImageData(0, 0, 64, 32).data;
    return { img, tint: `rgb(${tint(mainColour(pixels)).join(" ")})`, dark: darkLogo(pixels) };
  } catch {
    return null;
  }
}

function picture(file: string | null): Promise<Picture | null> {
  if (!file) return Promise.resolve(null);
  if (!pictures.has(file)) pictures.set(file, load(file));
  return pictures.get(file)!;
}

// Without large art, a blurred cover still gives the right mood.
const artOf = (g: Game) => g.hero ?? (g.customCover ? g.cover : (g.banner ?? g.cover));

/** A wide thumbnail. Covers are tall, so one is only used whole, and never cropped to fit. */
function Thumb({ game: g }: { game: Game }) {
  if (g.banner) return <img src={coverUrl(g.banner)} alt="" decoding="async" draggable={false} />;
  if (!g.cover) return <span>{g.name}</span>;
  return (
    <>
      <img className="behind" src={coverUrl(g.cover)} alt="" decoding="async" draggable={false} />
      <img className="whole" src={coverUrl(g.cover)} alt="" decoding="async" draggable={false} />
    </>
  );
}

/** One game's art, logo and colour, all ready to show. */
type View = { id: string; n: number; files: string; art: Picture | null; soft: boolean; logo: Picture | null };

/** Wide art for one game at a time. Opening its page and starting it are separate buttons. */
export function Hero({ games, featured, stateOf, sinceOf, startingId, rotate, stopped, busy, onNext, onFeature, onOpen, onPlay, onMenu }: {
  games: Game[];
  featured: Game;
  stateOf: (g: Game) => State;
  sinceOf: (g: Game) => number | undefined;
  startingId: string | null;
  rotate: boolean;
  stopped: boolean;
  busy: boolean;
  onNext: (id: string) => void;
  onFeature: (g: Game) => void;
  onOpen: (g: Game) => void;
  onPlay: (g: Game) => void;
  onMenu: (e: MouseEvent<HTMLElement>, g: Game) => void;
}) {
  // The game before stays for a moment, fading out.
  const [views, setViews] = useState<View[]>([]);
  const [held, setHeld] = useState<string | null>(null);
  const [hovered, setHovered] = useState(false);
  const [focused, setFocused] = useState(false);
  const [bannerVisible, setBannerVisible] = useState(true);
  const windowVisible = useSyncExternalStore(shown.onChange, shown.visible);
  const section = useRef<HTMLElement>(null);
  // Counts finished lines, so the next always starts, even if the game stays the same.
  const [round, setRound] = useState(0);
  const changed = useRef(0);
  const count = useRef(0);
  const pressed = useRef<Game | null>(null);

  const find = (id?: string | null) => games.find((g) => g.id === id);
  const target = find(held) ?? featured;
  const files = [artOf(target), target.logo, target.hero].join("|");

  // Everything about a game changes together, once its pictures are ready.
  useEffect(() => {
    let on = true;
    Promise.all([picture(artOf(target)), picture(target.logo)]).then(([art, logo]) => {
      if (!on) return;
      const view: View = { id: target.id, n: ++count.current, files, art, logo, soft: !target.hero };
      setViews((v) => {
        const last = v.at(-1);
        return last?.id === view.id && last.files === files ? v : [...v.slice(-1), view];
      });
      document.documentElement.style.setProperty("--tint", art?.tint ?? "var(--bg)");
    });
    return () => {
      on = false;
    };
  }, [target.id, files]);

  const view = views.at(-1);
  // Noted before the change can be seen or clicked.
  useLayoutEffect(() => {
    changed.current = performance.now();
    const t = setTimeout(() => setViews((v) => (v.length > 1 ? v.slice(-1) : v)), FADE);
    return () => clearTimeout(t);
  }, [view?.n]);

  // Load the others ahead of time, and let go of pictures no longer needed.
  const needed = games.flatMap((g) => [artOf(g), g.logo]).filter((f): f is string => !!f);
  useEffect(() => {
    for (const f of [...pictures.keys()]) if (!needed.includes(f)) pictures.delete(f);
    for (const f of needed) picture(f);
  }, [needed.join("|")]);

  useEffect(() => {
    const o = new IntersectionObserver((all) => setBannerVisible(all.at(-1)!.intersectionRatio >= 0.2), { threshold: [0, 0.2] });
    o.observe(section.current!);
    return () => o.disconnect();
  }, []);

  useEffect(() => {
    // After the click, which comes right behind this. Always listening, so a
    // press can never be left hanging.
    const up = () => setTimeout(() => setHeld(null));
    const ends = ["pointerup", "pointercancel", "blur"];
    for (const e of ends) addEventListener(e, up);
    return () => {
      for (const e of ends) removeEventListener(e, up);
    };
  }, []);

  // A button that gets disabled or removed loses focus without saying so.
  useEffect(() => {
    if (focused && !section.current!.contains(document.activeElement)) setFocused(false);
  });

  // What is on screen, which can lag a moment behind `target`.
  const g = find(view?.id) ?? target;
  const state = stateOf(g);
  const since = sinceOf(g);
  const going = rotation({
    on: rotate,
    games: games.length,
    stopped,
    running: games.some((o) => stateOf(o) === "running"),
    windowVisible,
    bannerVisible,
    hovered,
    focused,
    pressed: !!held,
    busy,
  });

  return (
    <section
      ref={section}
      className="hero"
      aria-label={state === "running" ? "Now playing" : "Recently played"}
      style={{ "--fade": `${FADE}ms`, "--every": `${EVERY}s` } as CSSProperties}
      onPointerEnter={() => setHovered(true)}
      onPointerLeave={() => setHovered(false)}
      // Only moving here with Tab counts. Coming back to the window focuses the last button too.
      onKeyUp={(e) => e.key === "Tab" && !e.altKey && setFocused(true)}
      onBlur={() => setFocused(false)}
    >
      <div className="scene" aria-hidden="true">
        {views.map((v) => v.art && (
          <img key={v.n} className={v.soft ? "soft" : undefined} src={v.art.img.src} crossOrigin="anonymous" alt="" draggable={false} />
        ))}
      </div>
      <div className="lead">
        <div className="about-game">
          {views.map((v) => {
            const o = find(v.id);
            if (!o) return null;
            const gone = v !== view;
            const [hours, last] = [duration(o.played), ago(o.lastPlayed)];
            return (
              <div key={v.n} className={gone ? "gone" : undefined} inert={gone}>
                <h1 className={o.name.length > 24 ? "long" : undefined}>
                  <button title={o.name} onClick={() => onOpen(o)} onContextMenu={(e) => onMenu(e, o)}>
                    {v.logo ? <img className={v.logo.dark ? "dark" : undefined} src={v.logo.img.src} crossOrigin="anonymous" alt={o.name} draggable={false} /> : o.name}
                  </button>
                </h1>
                <p className="facts">
                  {hours && <span><b>{hours}</b> played</span>}
                  {last && stateOf(o) !== "running" && <span>Last played <b>{/\d{4}/.test(last) ? last : last.toLowerCase()}</b></span>}
                </p>
              </div>
            );
          })}
        </div>
        {/* One button for every game, so a press can't be lost when the game changes. */}
        <div className="start">
          {since !== undefined ? (
            <p className="session"><Timer since={since} />this session</p>
          ) : (
            <button
              className="play"
              disabled={startingId === g.id || !!state}
              onPointerDown={(e) => {
                if (e.button !== 0) return;
                const id = meant(g.id, views.at(-2)?.id, performance.now() - changed.current);
                pressed.current = find(id) ?? g;
                setHeld(id);
              }}
              onClick={(e) => {
                // A click from the keyboard has no press before it.
                const game = (e.detail > 0 && pressed.current) || g;
                pressed.current = null;
                onPlay(game);
              }}
            >
              <Play />{playLabel(g, state, startingId === g.id)}
            </button>
          )}
          {state === "client" && <span className="on">Time counts once a match starts</span>}
        </div>
      </div>
      <div className="shelf">
        {games.map((o) => {
          const active = o.id === g.id;
          return (
            <button key={o.id} title={o.name} aria-label={`Show ${o.name}`} aria-pressed={active} onClick={() => onFeature(o)} onContextMenu={(e) => onMenu(e, o)}>
              <Thumb game={o} />
              {stateOf(o) === "running" && <i className="now running">Running</i>}
              {active && going !== "off" && (
                <i
                  key={`${view?.n}-${round}`}
                  className={`line ${going}`}
                  onAnimationEnd={() => {
                    setRound((n) => n + 1);
                    onNext(nextAfter(games.map((x) => x.id), g.id));
                  }}
                />
              )}
            </button>
          );
        })}
      </div>
    </section>
  );
}
