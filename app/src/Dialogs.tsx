import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, type Ignored } from "./api";
import { Close } from "./Icons";

function Dialog({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => ref.current?.showModal(), []);
  return (
    <dialog ref={ref} onClose={onClose} onMouseDown={(e) => e.target === ref.current && ref.current.close()}>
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

export function AddGame({ onClose, onAdded }: { onClose: () => void; onAdded: (name: string) => void }) {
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
          api.addGame(name, exe).then(() => onAdded(name.trim()), (x) => setError(String(x)));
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

/** The key goes straight to Windows Credential Manager and is never read back here. */
function CoverKey({ onError }: { onError: (e: unknown) => void }) {
  const [saved, setSaved] = useState<boolean | null>(null);
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => void api.hasKey().then(setSaved, onError), []);

  function save(k: string) {
    setBusy(true);
    setError("");
    api
      .setKey(k)
      .then(() => {
        setSaved(!!k);
        setKey("");
        if (k) api.findCovers(false).catch(onError);
      })
      .catch((e) => setError(String(e)))
      .finally(() => setBusy(false));
  }

  return (
    <>
      <h3>Covers from SteamGridDB</h3>
      <p className="muted">
        Fills in covers Steam doesn't have. PugPlay sends the names of those games, and just "Minecraft" for instances.
      </p>
      {saved ? (
        <div className="row">
          <span>Key saved<small>Kept in Windows Credential Manager</small></span>
          <button className="quiet" disabled={busy} onClick={() => save("")}>Remove key</button>
        </div>
      ) : (
        <form onSubmit={(e) => { e.preventDefault(); save(key.trim()); }}>
          <label htmlFor="key">API key</label>
          <div className="file">
            <input id="key" type="password" autoComplete="off" value={key} onChange={(e) => setKey(e.target.value)} />
            <button className="quiet" disabled={busy || !key.trim()}>{busy ? "Checking" : "Save"}</button>
          </div>
          {error && <p className="error" role="alert">{error}</p>}
          <button type="button" className="link" onClick={() => void api.openKeyPage()}>Get a free key</button>
        </form>
      )}
    </>
  );
}

export function Settings({ onClose, onChanged, onError }: {
  onClose: () => void;
  onChanged: () => void;
  onError: (e: unknown) => void;
}) {
  const [auto, setAuto] = useState<boolean | null>(null);
  const [ignored, setIgnored] = useState<Ignored[]>([]);
  const [scanning, setScanning] = useState(false);
  const load = () => api.ignored().then(setIgnored, onError);
  useEffect(() => {
    api.autostart().then(setAuto, onError);
    load();
  }, []);

  return (
    <Dialog title="Settings" onClose={onClose}>
      <label className="row">
        <span>
          Start with Windows
          <small>Tracks from the tray, without opening this window</small>
        </span>
        <input
          type="checkbox"
          role="switch"
          disabled={auto === null}
          checked={auto ?? false}
          onChange={(e) => {
            const on = e.target.checked;
            api.setAutostart(on).then(() => setAuto(on), onError);
          }}
        />
      </label>
      <div className="row">
        <span>
          Installed games
          <small>Checked automatically every few minutes</small>
        </span>
        <button
          className="quiet"
          disabled={scanning}
          onClick={() => {
            setScanning(true);
            api.rescan().then(onChanged, onError).finally(() => setScanning(false));
          }}
        >
          {scanning ? "Scanning" : "Scan now"}
        </button>
      </div>
      <CoverKey onError={onError} />
      <h3>Ignored games</h3>
      {ignored.length === 0 && <p className="muted">None. Right-click a game to leave it out.</p>}
      <ul className="ignored">
        {ignored.map(([id, name, store]) => (
          <li key={id}>
            <span>{name}<small>{store}</small></span>
            <button
              className="quiet"
              onClick={() => api.setIgnored(id, false).then(() => { load(); onChanged(); }, onError)}
            >
              Restore
            </button>
          </li>
        ))}
      </ul>
    </Dialog>
  );
}
