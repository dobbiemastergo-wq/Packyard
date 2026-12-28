import { useState } from "react";
import { explainCrashes, explainsCrashes } from "../crash/api";
import { saveTells, tells } from "../downloads/tell";
import { type PlayBackups, playBackups, savePlayBackups } from "../history/api";
import { About } from "./About";
import { Check, Setting } from "./controls";
import { LinksSetting, PackFilesSetting } from "./desktop";
import { PacksFolderSetting } from "./PacksFolderSetting";
import { useSaved } from "./useSaved";

/** What Packyard itself does. */
export function GeneralSettings(props: {
  onStorage: () => void;
  onMoved: (text: string) => Promise<void>;
  onError: (error: unknown) => void;
}) {
  const [explains, setExplains] = useSaved(explainsCrashes, explainCrashes, props.onError);
  const [backups, setBackups] = useSaved<PlayBackups>(playBackups, savePlayBackups, props.onError);
  const [notifies, setNotifies] = useState(tells);

  return (
    <>
      <About onError={props.onError} />
      <Setting
        title="Backups"
        text="Worlds are only backed up when they changed. Your own backups are never deleted."
      >
        {backups && (
          <>
            <Check
              label="Back up before you play"
              checked={backups.before}
              onChange={(before) => setBackups({ ...backups, before })}
            />
            <Check
              label="Back up after you play"
              checked={backups.after}
              onChange={(after) => setBackups({ ...backups, after })}
            />
            <label>
              Automatic backups to keep{" "}
              <select
                value={backups.keep}
                onChange={(e) => setBackups({ ...backups, keep: Number(e.target.value) })}
              >
                {[3, 5, 10, 20, 50].map((n) => (
                  <option key={n} value={n}>
                    {n}
                  </option>
                ))}
              </select>
            </label>
          </>
        )}
      </Setting>
      <Setting title="Crashes">
        {explains !== null && (
          <Check label="Explain crashes" checked={explains} onChange={setExplains} />
        )}
      </Setting>
      <Setting title="Notifications">
        <Check
          label="Tell me when a long download is done"
          checked={notifies}
          onChange={(on) => {
            saveTells(on);
            setNotifies(on);
          }}
        />
      </Setting>
      <PackFilesSetting onError={props.onError} />
      <LinksSetting onError={props.onError} />
      <PacksFolderSetting onMoved={props.onMoved} onError={props.onError} />
      <Setting title="Storage">
        <div className="buttons">
          <button onClick={props.onStorage}>Open storage</button>
        </div>
      </Setting>
    </>
  );
}
