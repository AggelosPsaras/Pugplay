import { useEffect, useState } from "react";
import { Dialog } from "../../src/Dialogs";
import type { PageProps } from "../../src/plugins";

/** `at` is in milliseconds, and `count` is how many skins the save after it changed. */
type Backup = { id: string; at: number; count: number; restore: boolean };

/** The backups made before each save, to go back to one. */
export function Backups({ account, ready, call, onRestore, onClose, onError }: {
  account: number;
  ready: boolean;
  call: PageProps["call"];
  onRestore: (id: string) => void;
  onClose: () => void;
  onError: (e: unknown) => void;
}) {
  const [all, setAll] = useState<Backup[] | null>(null);
  const [sure, setSure] = useState<string | null>(null);
  useEffect(() => void call<Backup[]>("backups", account).then(setAll, onError), [account, call, onError]);
  return (
    <Dialog title="Restore" className="settings-dialog" onClose={onClose}>
      <p className="muted">
        PugSkins makes a backup of League's settings before every save. Restoring one puts every skin in League back as it was then. Summoner
        spells stay as they are now.
      </p>
      {!ready && <p className="failed">You can restore when League is open, and you aren't in a queue, champion select or a game.</p>}
      {all?.length === 0 && <p className="pugskins-gap">There are no backups yet. The first save makes one.</p>}
      <ul className="pugskins-backups">
        {all?.map((b, i) => (
          <li key={b.id} className="row">
            <span>
              {new Date(b.at).toLocaleString()}
              <small>
                Before {b.restore ? "restoring" : "saving"} {b.count} {b.count === 1 ? "skin" : "skins"}
                {i === all.length - 1 && ". This is the first backup"}
              </small>
            </span>
            {sure === b.id ? (
              <span className="ask">
                <button className="quiet" disabled={!ready} onClick={() => onRestore(b.id)}>Put skins back</button>
                <button className="quiet" autoFocus onClick={() => setSure(null)}>Cancel</button>
              </span>
            ) : (
              <button className="quiet" disabled={!ready} onClick={() => setSure(b.id)}>Restore</button>
            )}
          </li>
        ))}
      </ul>
    </Dialog>
  );
}
