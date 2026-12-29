import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, type Game } from "./api";
import { Close } from "./Icons";
import pug from "../../logo/pugplay-pug.svg";

export function Dialog({ title, wide, className, keep, onClose, children }: {
  title: string;
  wide?: boolean;
  className?: string;
  /** Stays open when clicked outside. */
  keep?: boolean;
  onClose: () => void;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => ref.current?.showModal(), []);
  return (
    <dialog ref={ref} className={wide ? "wide-dialog" : className} onClose={onClose} onMouseDown={(e) => !keep && e.target === ref.current && ref.current.close()}>
      <div className="dialog-body">
        <header>
          <h2>{title}</h2>
          <button className="icon" aria-label="Close" onClick={() => ref.current?.close()}><Close /></button>
        </header>
        {children}
      </div>
    </dialog>
  );
}

/** Shown once to someone new: what PugPlay does, then how to get a key for covers. */
export function Welcome({ onClose, onError }: { onClose: () => void; onError: (e: unknown) => void }) {
  const [auto, setAuto] = useState(false);
  const [covers, setCovers] = useState(false);
  const [saved, setSaved] = useState(false);
  const go = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    // Seen is enough, however PugPlay is closed after this.
    api.welcomed().catch(onError);
    api.autostart().then(setAuto, onError);
  }, []);
  useEffect(() => go.current?.focus(), [covers, saved]);
  if (covers) return (
    <Dialog key="covers" title="Get missing covers" keep onClose={onClose}>
      <CoverKey onError={onError} onSaved={setSaved} />
      {!saved && <p className="muted">You can also do this later, in Settings.</p>}
      <div className="steps-end">
        <button className="quiet" onClick={() => setCovers(false)}>Back</button>
        <form method="dialog"><button ref={go} className={saved ? "primary" : "quiet"}>{saved ? "Done" : "Skip"}</button></form>
      </div>
    </Dialog>
  );
  return (
    <Dialog key="hello" title="Welcome to PugPlay" keep onClose={onClose}>
      <div className="welcome">
        <img src={pug} alt="" />
        <dl>
          <dt>Your games, in one place</dt>
          <dd>PugPlay finds your games from Steam, Epic Games, Ubisoft Connect, Riot Games, HoYoPlay, Minecraft and Roblox. Add anything else with the + at the top.</dd>
          <dt>Playtime counts by itself</dt>
          <dd>Start games here or as you always do. Close this window and PugPlay keeps counting from the tray, next to the clock.</dd>
          <dt>Your playtime stays on this PC</dt>
          <dd>There is no account. Only the covers on the next page need a free key, and you can skip that.</dd>
        </dl>
      </div>
      <label className="row">
        <span>Start with Windows<small>So no playtime is missed. You can change this in Settings.</small></span>
        <input
          type="checkbox"
          role="switch"
          checked={auto}
          onChange={(e) => {
            const on = e.target.checked;
            api.setAutostart(on).then(() => setAuto(on), onError);
          }}
        />
      </label>
      <button ref={go} className="primary next" onClick={() => setCovers(true)}>Next</button>
    </Dialog>
  );
}

export function AddGame({ onClose, onAdded }: { onClose: () => void; onAdded: (name: string, id: string, askFolder: boolean) => void }) {
  const [name, setName] = useState("");
  const [exe, setExe] = useState("");
  const [error, setError] = useState("");

  async function choose() {
    const f = await open({ title: "Choose the game's program", filters: [{ name: "Programs", extensions: ["exe"] }] });
    if (!f) return;
    setExe(f);
    setName((n) => n || f.split("\\").pop()!.replace(/\.exe$/i, ""));
  }

  return (
    <Dialog title="Add a game" onClose={onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          api.addGame(name, exe).then(([id, ask]) => onAdded(name.trim(), id, ask), (x) => setError(String(x)));
        }}
      >
        <label htmlFor="exe">Program</label>
        <div className="file">
          <input id="exe" readOnly value={exe} placeholder="The game's .exe file" onClick={choose} />
          <button type="button" className="quiet" onClick={choose}>Browse</button>
        </div>
        <label htmlFor="name">Name</label>
        <input id="name" value={name} onChange={(e) => setName(e.target.value)} />
        {error && <p className="error" role="alert">{error}</p>}
        <button className="primary" disabled={!exe || !name.trim()}>Add game</button>
      </form>
    </Dialog>
  );
}

function Thumb({ url, label, disabled, onPick }: { url: string; label: string; disabled: boolean; onPick: () => void }) {
  const [src, setSrc] = useState("");
  const [gone, setGone] = useState(false);
  useEffect(() => {
    let made = "";
    let closed = false;
    api.coverThumb(url).then(
      (data) => {
        if (!closed) setSrc((made = URL.createObjectURL(new Blob([data]))));
      },
      () => setGone(true),
    );
    return () => {
      closed = true;
      URL.revokeObjectURL(made);
    };
  }, [url]);
  if (gone) return null;
  return (
    <button type="button" className="face" aria-label={label} disabled={disabled || !src} onClick={onPick}>
      {src && <img src={src} alt="" draggable={false} />}
    </button>
  );
}

export function LauncherPicker({ onClose, onChosen }: { onClose: () => void; onChosen: (name: string) => void }) {
  const [list, setList] = useState<[string, string][]>([]);
  const [current, setCurrent] = useState<string | null>(null);
  const [error, setError] = useState("");
  const failed = (e: unknown) => setError(String(e));
  useEffect(() => {
    api.minecraftLaunchers().then(([all, now]) => {
      setList(all);
      setCurrent(now);
    }, failed);
  }, []);
  const use = (key: string) => api.setMinecraftLauncher(key).then(onChosen, failed);

  async function another() {
    const f = await open({ title: "Choose a Minecraft launcher", filters: [{ name: "Programs", extensions: ["exe"] }] });
    if (f) await use(`exe:${f}`);
  }

  return (
    <Dialog title="Open Minecraft with" onClose={onClose}>
      <div className="choices">
        {list.map(([key, name]) => (
          <button key={key} onClick={() => use(key)}>
            {name}
            {key === current && <small>In use</small>}
          </button>
        ))}
        <button onClick={() => void another().catch(failed)}>Choose another...</button>
      </div>
      {error && <p className="error" role="alert">{error}</p>}
      <p className="muted">PugPlay remembers this. Right-click Minecraft to change it.</p>
    </Dialog>
  );
}

export function CoverPicker({ game, onClose, onDone }: { game: Game; onClose: () => void; onDone: () => void }) {
  const [options, setOptions] = useState<[string, string][] | null | undefined>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    api.coverOptions(game.id).then(setOptions, (e) => {
      setOptions([]);
      setError(String(e));
    });
  }, [game.id]);

  function use(save: Promise<void>) {
    setBusy(true);
    setError("");
    save.then(onDone, (e) => setError(String(e))).finally(() => setBusy(false));
  }

  async function file() {
    const f = await open({
      title: `Cover for ${game.name}`,
      filters: [{ name: "Pictures", extensions: ["png", "jpg", "jpeg", "webp"] }],
    });
    if (f) use(api.setCover(game.id, f));
  }

  return (
    <Dialog title={`Cover for ${game.name}`} wide onClose={onClose}>
      {options === undefined && <p className="muted">Looking for covers</p>}
      {options === null && (
        <p className="muted">To choose from SteamGridDB, add a key in Settings.</p>
      )}
      {options?.length === 0 && !error && <p className="muted">SteamGridDB has no covers for this game.</p>}
      {options && options.length > 0 && (
        <div className="options">
          {options.map(([url, thumb], i) => (
            <Thumb
              key={url}
              url={thumb}
              label={`Cover ${i + 1}`}
              disabled={busy}
              onPick={() => use(api.chooseCover(game.id, url))}
            />
          ))}
        </div>
      )}
      {error && <p className="error" role="alert">{error}</p>}
      <button className="quiet from-file" disabled={busy} onClick={() => void file().catch((e) => setError(String(e)))}>
        Choose a file
      </button>
    </Dialog>
  );
}

/** Steps to get a SteamGridDB key, and where to paste it. The key goes
 *  straight to Windows Credential Manager and is never read back here. */
export function KeyForm({ onError, onSaved }: { onError: (e: unknown) => void; onSaved: () => void }) {
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  function save() {
    setBusy(true);
    setError("");
    api
      .setKey(key.trim())
      .then(() => {
        onSaved();
        api.findCovers(false).catch(onError);
      })
      .catch((e) => setError(String(e)))
      .finally(() => setBusy(false));
  }

  return (
    <form onSubmit={(e) => { e.preventDefault(); save(); }}>
      <ol className="steps">
        <li><button type="button" className="link" onClick={() => void api.openKeyPage()}>Open SteamGridDB</button> and sign in with your Steam account.</li>
        <li>Go to Preferences, then API, and choose Generate API key.</li>
        <li>Copy the key and paste it here:</li>
      </ol>
      <label htmlFor="key">API key</label>
      <div className="file">
        <input id="key" type="password" autoComplete="off" value={key} onChange={(e) => setKey(e.target.value)} />
        <button className="quiet" disabled={busy || !key.trim()}>{busy ? "Checking" : "Save"}</button>
      </div>
      {error && <p className="error" role="alert">{error}</p>}
    </form>
  );
}

/** For the welcome. Settings has rows of its own for the same key. */
function CoverKey({ onError, onSaved }: { onError: (e: unknown) => void; onSaved: (on: boolean) => void }) {
  const [saved, setSaved] = useState<boolean | null>(null);
  useEffect(() => void api.hasKey().then(setSaved, onError), []);
  useEffect(() => { if (saved !== null) onSaved(saved); }, [saved]);
  return (
    <>
      <p className="muted">
        SteamGridDB is a free website with covers for games that Steam has none for. PugPlay sends it the names of those games.
      </p>
      {saved ? (
        <div className="row">
          <span>Key saved<small>Kept in Windows Credential Manager</small></span>
          <button className="quiet" onClick={() => api.setKey("").then(() => setSaved(false), onError)}>Remove key</button>
        </div>
      ) : (
        <KeyForm onError={onError} onSaved={() => setSaved(true)} />
      )}
    </>
  );
}
