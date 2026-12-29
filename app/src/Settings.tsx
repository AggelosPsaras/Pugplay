import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, type Ignored, type Scan } from "./api";
import { SIZES } from "./cover";
import { Dialog, KeyForm } from "./Dialogs";
import { scanText } from "./time";

function Section({ title, children }: { title: string; children: ReactNode }) {
  return <section aria-label={title}><h3>{title}</h3>{children}</section>;
}

function Toggle({ name, about, on, disabled, onChange }: {
  name: string;
  about: string;
  /** Null until it is known. */
  on: boolean | null;
  disabled?: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <label className="row">
      <span>{name}<small>{about}</small></span>
      <input type="checkbox" role="switch" disabled={disabled || on === null} checked={on ?? false} onChange={(e) => onChange(e.target.checked)} />
    </label>
  );
}

export function Settings({ scan, names, onNames, cover, onCover, rotate, noMotion, onRotate, onClose, onChanged, onError }: {
  scan: Scan | null;
  names: boolean;
  onNames: (on: boolean) => void;
  cover: number;
  onCover: (size: number) => void;
  rotate: boolean;
  noMotion: boolean;
  onRotate: (on: boolean) => void;
  onClose: () => void;
  onChanged: () => void;
  onError: (e: unknown) => void;
}) {
  const [auto, setAuto] = useState<boolean | null>(null);
  const [discord, setDiscord] = useState<boolean | null>(null);
  const [ignored, setIgnored] = useState<Ignored[]>([]);
  const [versions, setVersions] = useState<[string, string | null] | null>(null);
  const [key, setKey] = useState<boolean | null>(null);
  const [addingKey, setAddingKey] = useState(false);
  const [removingKey, setRemovingKey] = useState(false);
  const [now, setNow] = useState(Date.now);
  const covers = useRef<HTMLDivElement>(null);
  const load = () => api.ignored().then(setIgnored, onError);
  useEffect(() => {
    api.autostart().then(setAuto, onError);
    api.discordRoblox().then(setDiscord, onError);
    api.versions().then(setVersions, onError);
    api.hasKey().then(setKey, onError);
    load();
  }, []);
  // Keeps "min ago" right while this stays open.
  useEffect(() => {
    setNow(Date.now());
    const t = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(t);
  }, [scan?.lastScan]);

  // Its steps open below it, which can be out of sight.
  useEffect(() => {
    if (addingKey) covers.current?.scrollIntoView();
  }, [addingKey]);

  /** The button that was pressed is gone, so the keyboard goes on from here. */
  const keyChanged = (on: boolean) => {
    setKey(on);
    setAddingKey(false);
    setRemovingKey(false);
    covers.current?.focus();
  };

  return (
    <Dialog title="Settings" className="settings-dialog" onClose={onClose}>
      <div className="settings">
        <Section title="General">
          <div className="block">
            <Toggle
              name="Start with Windows"
              about="Tracks from the tray, without opening this window"
              on={auto}
              onChange={(on) => void api.setAutostart(on).then(() => setAuto(on), onError)}
            />
            {versions && (
              <div className="row">
                <span>
                  {versions[1] ? `Version ${versions[1]} is available` : "Version"}
                  <small>{versions[1] ? `You have ${versions[0]}. Open the new installer over it to keep your data.` : "Looks for a new one about once a day"}</small>
                </span>
                {versions[1] ? <button className="quiet" onClick={() => void api.openReleases()}>Open download page</button> : <span>{versions[0]}</span>}
              </div>
            )}
          </div>
        </Section>

        <Section title="Appearance">
          <div className="block">
            <div className="row">
              <span id="cover-size">Cover size<small>Of the games in the library</small></span>
              <select aria-labelledby="cover-size" value={cover} onChange={(e) => onCover(Number(e.target.value))}>
                {SIZES.map(([label, size]) => <option key={size} value={size}>{label}</option>)}
              </select>
            </div>
            <Toggle name="Show names" about="Under each cover in the library" on={names} onChange={onNames} />
            <Toggle
              name="Rotate the banner"
              about={noMotion ? "Off while Windows animations are off" : "Shows your 5 most recent games in turn"}
              on={rotate && !noMotion}
              disabled={noMotion}
              onChange={onRotate}
            />
          </div>
        </Section>

        <Section title="Library & Launchers">
          <div className="block">
            <div className="row">
              <span>
                Installed games
                <small>Checked when you open PugPlay and after you play</small>
                <small role="status">{scan?.scanWaiting ? "Will scan when your game closes" : scanText(scan?.lastScan ?? null, now)}</small>
              </span>
              <button
                className="quiet"
                disabled={!scan || scan.scanning || scan.scanWaiting}
                onClick={() => void api.rescan().catch(onError)}
              >
                {scan?.scanning ? "Scanning" : "Scan now"}
              </button>
            </div>
            <div className="row" ref={covers} tabIndex={-1}>
              <span>
                Covers from SteamGridDB
                <small>{key
                  ? "On. Your key is kept in Windows Credential Manager"
                  : "A free website with covers for games that Steam has none for. PugPlay sends it the names of those games."}</small>
              </span>
              {key === false && (
                <button className="quiet" aria-expanded={addingKey} onClick={() => setAddingKey(!addingKey)}>{addingKey ? "Cancel" : "Add key"}</button>
              )}
            </div>
            {addingKey && !key && <KeyForm onError={onError} onSaved={() => keyChanged(true)} />}
            <div className="row">
              <span>
                Ignored games
                <small>{ignored.length ? "Left out of your library and not tracked" : "None. Right-click a game to leave it out."}</small>
              </span>
            </div>
            {ignored.length > 0 && (
              <ul className="ignored">
                {ignored.map(([id, name, store]) => (
                  <li key={id}>
                    <span>{name}<small>{store}</small></span>
                    <button
                      className="quiet"
                      aria-label={`Restore ${name}`}
                      onClick={() => api.setIgnored(id, false).then(() => { load(); onChanged(); }, onError)}
                    >
                      Restore
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
          {key && (
            <div className="block apart">
              <div className="row">
                <span>
                  {removingKey ? "Remove your SteamGridDB key?" : "Remove SteamGridDB key"}
                  <small>Covers you already have stay. To look for more, you have to add a key again.</small>
                </span>
                {removingKey ? (
                  <span className="ask">
                    <button className="quiet" onClick={() => void api.setKey("").then(() => keyChanged(false), onError)}>Remove</button>
                    <button className="quiet" autoFocus onClick={() => setRemovingKey(false)}>Keep</button>
                  </span>
                ) : (
                  <button className="quiet" onClick={() => setRemovingKey(true)}>Remove key</button>
                )}
              </div>
            </div>
          )}
        </Section>

        <Section title="Privacy">
          <div className="block">
            <Toggle
              name="Show my Roblox game on Discord"
              about="Its name, icon and how long you've been in it"
              on={discord}
              onChange={(on) => void api.setDiscordRoblox(on).then(() => setDiscord(on), onError)}
            />
          </div>
        </Section>
      </div>
    </Dialog>
  );
}
