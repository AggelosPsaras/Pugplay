import { Component, lazy, Suspense, useMemo, useState, type ReactNode } from "react";
import { api } from "./api";
import { caller, iconOf, loadPage, type Manifest, type Plugin } from "./plugins";

const why = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Turns plugins on and off. `broken` has the errors of their pages. */
export function PluginsPage({ plugins, broken, onTurn, onError }: {
  plugins: Plugin[];
  broken: Record<string, string>;
  onTurn: (id: string) => void;
  onError: (e: unknown) => void;
}) {
  const [busy, setBusy] = useState<string[]>([]);
  function turn(p: Plugin, on: boolean) {
    setBusy((b) => [...b, p.id]);
    onTurn(p.id);
    api.turnPlugin(p.id, on).catch(onError).finally(() => setBusy((b) => b.filter((id) => id !== p.id)));
  }
  return (
    <div className="storage plugins">
      <h1>Plugins</h1>
      <p className="muted">Extra features that come with PugPlay. They are off until you turn them on.</p>
      <p className="warn">Plugins run code on your PC with the same rights as PugPlay. PugPlay never downloads or installs them.</p>
      <ul>
        {plugins.map((p) => {
          const error = p.error ?? broken[p.id];
          const name = p.manifest?.name ?? p.id;
          const icon = iconOf(p.manifest);
          return (
            <li key={p.id}>
              <label>
                <span className="square">{icon && <img src={icon} alt="" />}</span>
                <span>
                  <b>{name}</b>{p.manifest && <small> {p.manifest.version}</small>}
                  {p.manifest && <small className="about-plugin">{p.manifest.description}</small>}
                  {p.state === "starting" && <small className="about-plugin">Starting</small>}
                </span>
                <input
                  type="checkbox"
                  role="switch"
                  aria-label={name}
                  disabled={!p.manifest || busy.includes(p.id)}
                  checked={p.state === "on" || p.state === "starting"}
                  onChange={(e) => turn(p, e.target.checked)}
                />
              </label>
              {error && <p className="error" role="alert">{p.state === "on" ? "Its page doesn't work" : "It isn't running"}. {error}</p>}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

/** Keeps a page that crashes from taking the window with it. */
class Guard extends Component<{ onBroken: (error: string) => void; children: ReactNode }, { error: string | null }> {
  state = { error: null };
  static getDerivedStateFromError = (e: unknown) => ({ error: why(e) });
  componentDidCatch(e: unknown) {
    this.props.onBroken(why(e));
  }
  render() {
    if (this.state.error === null) return this.props.children;
    return <p className="error" role="alert">This plugin's page stopped working. {this.state.error}</p>;
  }
}

export function PluginPage({ manifest, onBroken, onError }: {
  manifest: Manifest;
  onBroken: (error: string) => void;
  onError: (e: unknown) => void;
}) {
  // Made once per opening, so a page that failed to load can be tried again.
  const [Page, call] = useMemo(() => [lazy(() => loadPage(manifest)), caller(manifest.id)], [manifest.id]);
  return <Guard onBroken={onBroken}><Suspense><Page call={call} onError={onError} /></Suspense></Guard>;
}
