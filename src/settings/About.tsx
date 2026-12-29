import { getVersion } from "@tauri-apps/api/app";
import { useEffect, useState } from "react";
import { askToUpdate, findUpdate, useAppUpdate } from "../updateCheck";
import { Dialog } from "../ui";
import { Setting } from "./controls";
import { newestFirst } from "./releases";

const notes = newestFirst(
  import.meta.glob<string>("../../release-notes/*.md", {
    query: "?raw",
    import: "default",
    eager: true,
  }),
);

/** Which Packyard this is, what is new in it, and whether there is a newer one. */
export function About(props: { onError: (error: unknown) => void }) {
  const [version, setVersion] = useState("");
  const [reading, setReading] = useState(false);
  const [state, setState] = useState<"" | "looking" | "newest">("");
  const { found } = useAppUpdate();
  useEffect(() => {
    getVersion().then(setVersion, () => {});
  }, []);

  async function look() {
    setState("looking");
    try {
      setState((await findUpdate()) ? "" : "newest");
    } catch (error) {
      setState("");
      props.onError(error);
    }
  }

  return (
    <Setting title="Packyard" text={version && `Version ${version}`}>
      <div className="buttons">
        {found ? (
          <button className="primary" onClick={() => askToUpdate(true)}>
            Update to {found.version}
          </button>
        ) : (
          <button disabled={state === "looking"} onClick={() => void look()}>
            {state === "looking" ? "Looking…" : "Check for updates"}
          </button>
        )}
        <button onClick={() => setReading(true)}>What's new</button>
      </div>
      {state === "newest" && !found && <p role="status">You have the newest version.</p>}
      <div className="legal">
        <p>
          Game pictures, such as blocks, items and banners, come from the Minecraft on this PC, or straight from
          Mojang.
        </p>
        <p>Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.</p>
      </div>
      {reading && (
        <Dialog title="What's new in Packyard" closeBeside onClose={() => setReading(false)}>
          <div className="all-notes">
            {notes.map((release) => (
              <section key={release.version}>
                <h3>{release.version}</h3>
                <p className="release-notes">{release.text}</p>
              </section>
            ))}
          </div>
          <div className="buttons">
            <button onClick={() => setReading(false)}>Close</button>
          </div>
        </Dialog>
      )}
    </Setting>
  );
}
