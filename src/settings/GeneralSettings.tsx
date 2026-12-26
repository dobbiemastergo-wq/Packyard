import { explainCrashes, explainsCrashes } from "../crash/api";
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

  return (
    <>
      <About onError={props.onError} />
      <Setting
        title="World backups"
        text="Only of worlds that changed. The last five of each world stay."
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
          </>
        )}
      </Setting>
      <Setting title="Crashes">
        {explains !== null && (
          <Check label="Explain crashes" checked={explains} onChange={setExplains} />
        )}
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
