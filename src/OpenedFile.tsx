import { useEffect, useState } from "react";
import type { ExpectPack } from "./App";
import { loaderNames } from "./api";
import { importOpened, type Preview, previewOpened } from "./desktopApi";
import { downloads } from "./downloads/downloads";
import { importedNotice } from "./packFilesApi";
import "./share.css";
import { Dialog, Problem, Progress } from "./ui";

function describe({ loader, minecraft, mods, size }: Preview) {
  const megabytes = Math.round(size / 1_000_000);
  return [
    `${loaderNames[loader]} ${minecraft}`,
    mods.length === 1 ? "1 mod" : `${mods.length} mods`,
    megabytes < 1 ? "less than 1 MB to download" : `${megabytes} MB to download`,
  ].join(" · ");
}

/** Shows what is in a pack file that the player opened, before it is imported. */
export function OpenedFile(props: {
  path: string;
  onClose: () => void;
  expectPack: ExpectPack;
}) {
  const { path } = props;
  const [found, setFound] = useState<Preview | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    previewOpened(path).then(setFound, (e) => setError(String(e)));
  }, [path]);

  function add(preview: Preview) {
    const arrived = props.expectPack();
    downloads.run({
      label: `Importing ${preview.name}`,
      work: (onStep) => importOpened(path, onStep),
      done: (imported) => arrived(imported.pack, importedNotice(imported)),
    });
    props.onClose();
  }

  return (
    <Dialog title="Import this pack?" onClose={props.onClose}>
      <div className="share">
        <p>{path.split(/[\\/]/).at(-1)}</p>
        {!found && !error && <Progress label="Looking inside" step={null} />}
        {found && (
          <>
            <div>
              <h3>
                {found.name} {found.version}
              </h3>
              <p>{describe(found)}</p>
            </div>
            {found.mods.length > 0 && (
              <ul className="names">
                {found.mods.map((name) => (
                  <li key={name}>{name}</li>
                ))}
              </ul>
            )}
          </>
        )}
      </div>
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      <div className="buttons">
        <button onClick={props.onClose}>{found ? "Cancel" : "Close"}</button>
        {found && (
          <button className="primary" onClick={() => add(found)}>
            Import pack
          </button>
        )}
      </div>
    </Dialog>
  );
}
