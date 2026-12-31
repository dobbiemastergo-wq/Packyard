import { useState } from "react";
import { Dialog, Problem } from "../ui";
import * as api from "./api";

/** For who isn't signed in: they add the file themselves. */
export function UseSkin({ skin, onClose }: { skin: api.Skin; onClose: () => void }) {
  const [saved, setSaved] = useState<string | null>(null);
  const [error, setError] = useState("");

  async function attempt(action: () => Promise<void>) {
    setError("");
    try {
      await action();
    } catch (e) {
      setError(String(e));
    }
  }

  const save = () =>
    attempt(async () => {
      const name = await api.exportSkin(skin.id);
      if (name) setSaved(name);
    });

  return (
    <Dialog title={`Use ${skin.name} in Minecraft`} onClose={onClose}>
      <p>Sign in at the top of Packyard to put skins on with one click. Without that, it takes two steps.</p>
      <ol className="steps">
        <li>
          <strong>Save the skin file somewhere you can find it</strong>
          <div className="buttons">
            <button className={saved ? "" : "primary"} onClick={() => void save()}>
              {saved ? "Save again" : "Save skin file"}
            </button>
            {saved && <button onClick={() => void attempt(api.showExportedSkin)}>Show file</button>}
          </div>
          {saved && <p role="status">Saved as {saved}</p>}
        </li>
        <li>
          <strong>Add it in the Minecraft Launcher</strong>
          <p>
            Open Minecraft: Java Edition, then <b>Skins</b> and <b>New skin</b>. Choose{" "}
            <b>{skin.arms === "slim" ? "Slim" : "Classic"}</b>, browse to the file, and press{" "}
            <b>Save &amp; Use</b>.
          </p>
        </li>
      </ol>
      <p>
        No launcher at hand? You can also upload the file on minecraft.net: sign in and choose
        Change Skin.
      </p>
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      <div className="buttons">
        <button onClick={() => void attempt(api.openSkinSite)}>Open minecraft.net</button>
        <button onClick={onClose}>Done</button>
      </div>
    </Dialog>
  );
}
