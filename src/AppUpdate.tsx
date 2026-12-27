import { useEffect, useState } from "react";
import * as api from "./api";
import { askToUpdate, findUpdate, useAppUpdate } from "./updateCheck";
import { useJobs } from "./downloads/downloads";
import { isActive } from "./downloads/queue";
import { Glyph } from "./icons";
import { Dialog } from "./ui";
import { updateFailed, updateStarts } from "./useOpened";

const CHECK_EVERY = 6 * 60 * 60 * 1000;

/** A button that appears once a newer Packyard is downloaded and ready to install. */
export function AppUpdate({ onError }: { onError: (error: unknown) => void }) {
  const { found, asking } = useAppUpdate();
  const busy = useJobs().some(isActive);
  const [installing, setInstalling] = useState(false);

  useEffect(() => {
    // Being offline is no reason to bother the player. The next check tries again.
    const check = () => void findUpdate().catch(() => {});
    check();
    const timer = setInterval(check, CHECK_EVERY);
    return () => clearInterval(timer);
  }, []);

  async function install() {
    setInstalling(true);
    updateStarts();
    try {
      await api.installAppUpdate();
    } catch (error) {
      updateFailed();
      askToUpdate(false);
      onError(error);
    } finally {
      setInstalling(false);
    }
  }

  if (!found) return null;
  return (
    <>
      <button className="app-update" aria-label="Update Packyard" onClick={() => askToUpdate(true)}>
        <Glyph name="import" />
        <span>
          Update<span className="app-update-name"> Packyard</span>
        </span>
      </button>
      {asking && (
        <Dialog
          title={`Packyard ${found.version} is ready`}
          onClose={() => !installing && askToUpdate(false)}
        >
          {found.notes && <p className="release-notes">{found.notes}</p>}
          <p>Packyard closes for a moment and opens again. Your packs stay as they are.</p>
          {busy && <p>What is under Downloads isn't finished yet, and stops if you update now.</p>}
          <div className="buttons">
            <button disabled={installing} onClick={() => askToUpdate(false)}>
              Later
            </button>
            <button className="primary" disabled={installing} onClick={() => void install()}>
              {installing ? "Updating…" : "Restart and update"}
            </button>
          </div>
        </Dialog>
      )}
    </>
  );
}
