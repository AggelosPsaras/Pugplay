import { useEffect, useRef, useState, type MouseEvent } from "react";
import { ago, coverUrl, duration, type Game } from "./api";
import { darkLogo, mainColour, tint } from "./colour";
import { Play } from "./Icons";
import { playLabel, type State } from "./now";
import { Timer } from "./Timer";

/** Loads a picture and a small copy of its pixels. */
async function look(file: string): Promise<{ src: string; pixels: Uint8ClampedArray }> {
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.src = coverUrl(file);
  await img.decode();
  const c = document.createElement("canvas");
  c.width = 64;
  c.height = 32;
  const x = c.getContext("2d", { willReadFrequently: true })!;
  x.drawImage(img, 0, 0, 64, 32);
  return { src: img.src, pixels: x.getImageData(0, 0, 64, 32).data };
}

type Layer = { src: string; soft: boolean };

/** Wide art for one game. Opening its page and starting it are separate buttons. */
export function Hero({ games, featured: g, stateOf, sinceOf, starting, onFeature, onOpen, onPlay, onMenu }: {
  games: Game[];
  featured: Game;
  stateOf: (g: Game) => State;
  sinceOf: (g: Game) => number | undefined;
  starting: boolean;
  onFeature: (g: Game) => void;
  onOpen: (g: Game) => void;
  onPlay: (g: Game) => void;
  onMenu: (e: MouseEvent<HTMLElement>, g: Game) => void;
}) {
  // The new picture fades in over the old one.
  const [layers, setLayers] = useState<Layer[]>([]);
  const [logo, setLogo] = useState<{ file: string; src: string; dark: boolean } | null>(null);
  const old = useRef(0);

  // Without large art, a blurred cover still gives the right mood.
  const file = g.hero ?? (g.customCover ? g.cover : (g.banner ?? g.cover));
  const soft = !g.hero;
  useEffect(() => {
    let on = true;
    const show = (next: Layer[], colour: string) => {
      document.documentElement.style.setProperty("--tint", colour);
      setLayers((now) => [...now.slice(-1), ...next]);
      clearTimeout(old.current);
      old.current = window.setTimeout(() => setLayers(next), 450);
    };
    const none = () => on && show([], "var(--bg)");
    if (!file) none();
    else {
      look(file).then(({ src, pixels }) => {
        if (on) show([{ src, soft }], `rgb(${tint(mainColour(pixels)).join(" ")})`);
      }, none);
    }
    return () => {
      on = false;
    };
  }, [file, soft]);
  useEffect(() => () => clearTimeout(old.current), []);

  useEffect(() => {
    let on = true;
    const file = g.logo;
    if (file) look(file).then(({ src, pixels }) => on && setLogo({ file, src, dark: darkLogo(pixels) }), () => on && setLogo(null));
    return () => {
      on = false;
    };
  }, [g.logo]);

  const state = stateOf(g);
  const since = sinceOf(g);
  const [hours, last] = [duration(g.played), ago(g.lastPlayed)];
  return (
    <section className="hero" aria-label={state === "running" ? "Now playing" : "Last played"}>
      <div className="scene" aria-hidden="true">
        {layers.map((l) => <img key={l.src} className={l.soft ? "soft" : undefined} src={l.src} crossOrigin="anonymous" alt="" draggable={false} />)}
      </div>
      <div className="lead" key={g.id}>
        <h1>
          <button title={g.name} onClick={() => onOpen(g)} onContextMenu={(e) => onMenu(e, g)}>
            {g.logo && logo?.file === g.logo ? <img className={logo.dark ? "dark" : undefined} src={logo.src} alt={g.name} draggable={false} /> : g.name}
          </button>
        </h1>
        {(hours || last) && (
          <p className="facts">
            {hours && <span><b>{hours}</b> played</span>}
            {last && state !== "running" && <span>Last played <b>{/\d{4}/.test(last) ? last : last.toLowerCase()}</b></span>}
          </p>
        )}
        {since !== undefined ? (
          <p className="session"><Timer since={since} />this session</p>
        ) : (
          <p className="start">
            <button className="play" disabled={starting || !!state} onClick={() => onPlay(g)}>
              <Play />{playLabel(g, state, starting)}
            </button>
            {state === "client" && <span className="on">Time counts once a match starts</span>}
          </p>
        )}
      </div>
      <div className="shelf">
        {games.filter((o) => o.id !== g.id).map((o) => {
          const art = o.customCover ? o.cover : (o.banner ?? o.cover);
          return (
            <button key={o.id} title={o.name} aria-label={`Show ${o.name}`} onClick={() => onFeature(o)} onContextMenu={(e) => onMenu(e, o)}>
              {art ? <img src={coverUrl(art)} alt="" decoding="async" draggable={false} /> : <span>{o.name}</span>}
              {stateOf(o) === "running" && <i className="now running">Running</i>}
            </button>
          );
        })}
      </div>
    </section>
  );
}
