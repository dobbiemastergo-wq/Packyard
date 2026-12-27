import { useEffect, useState } from "react";
import type { ExpectPack } from "./App";
import { loaderNames } from "./api";
import { downloads } from "./downloads/downloads";
import "./share.css";
import { installShared, readCode, type SharedPack } from "./shareApi";
import { Dialog, Problem, Progress } from "./ui";

function size(files: SharedPack["files"]) {
  const megabytes = files.reduce((sum, file) => sum + file.size, 0) / 1_000_000;
  return megabytes < 1 ? "less than 1 MB" : `${Math.round(megabytes)} MB`;
}

export function UseCode(props: { onClose: () => void; expectPack: ExpectPack }) {
  const [code, setCode] = useState("");
  const [found, setFound] = useState<SharedPack | null>(null);
  const [error, setError] = useState("");

  // Looks the code up as soon as it is pasted, and ignores answers that arrive too late.
  useEffect(() => {
    setFound(null);
    setError("");
    if (!code.trim()) return;
    let current = true;
    const timer = setTimeout(() => {
      readCode(code).then(
        (result) => current && setFound(result),
        (e) => current && setError(String(e)),
      );
    }, 300);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [code]);

  function add(pack: SharedPack) {
    const arrived = props.expectPack();
    downloads.run({
      label: `Adding ${pack.name}`,
      work: (onStep) => installShared(code, onStep),
      done: (made) => arrived(made, { text: `${made.name} was added to your packs` }),
    });
    props.onClose();
  }

  return (
    <Dialog title="Use a code" onClose={props.onClose}>
      <div className="share">
        <textarea
          aria-label="Code"
          placeholder="Paste the code from your friend here"
          rows={found ? 2 : 5}
          value={code}
          onChange={(e) => setCode(e.target.value)}
          spellCheck={false}
          autoFocus
        />
        {code.trim() && !found && !error && <Progress label="Looking up the mods" step={null} />}
        {found && (
          <>
            <div>
              <h3>{found.name}</h3>
              <p>
                {loaderNames[found.loader]} {found.minecraft} ·{" "}
                {found.files.length === 1 ? "1 file" : `${found.files.length} files`} ·{" "}
                {size(found.files)}
              </p>
            </div>
            <ul className="names">
              {found.files.map((file) => (
                <li key={file.path}>{file.title}</li>
              ))}
            </ul>
            {found.missing > 0 && (
              <p>
                {found.missing === 1 ? "1 file is" : `${found.missing} files are`} no longer on
                Modrinth, so the pack may not work.
              </p>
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
        <button onClick={props.onClose}>Cancel</button>
        <button className="primary" disabled={!found} onClick={() => found && add(found)}>
          Add pack
        </button>
      </div>
    </Dialog>
  );
}
