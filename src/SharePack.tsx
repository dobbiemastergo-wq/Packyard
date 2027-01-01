import { useEffect, useState } from "react";
import type { Pack } from "./api";
import { exportPack } from "./packFilesApi";
import "./share.css";
import { type ShareCode, sharePack } from "./shareApi";
import { Dialog, Problem, Progress } from "./ui";

export function SharePack({ pack, onClose }: { pack: Pack; onClose: () => void }) {
  const [shared, setShared] = useState<ShareCode | null>(null);
  const [copied, setCopied] = useState(false);
  const [saving, setSaving] = useState<"busy" | "done" | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    let current = true;
    sharePack(pack.id).then(
      (result) => current && setShared(result),
      (e) => current && setError(String(e)),
    );
    return () => {
      current = false;
    };
  }, [pack.id]);

  async function save() {
    setSaving("busy");
    setError("");
    try {
      const gone = await exportPack(pack.id, "packyard", null);
      setSaving(gone ? "done" : null);
      if (gone?.length) setError(`The pack itself doesn't have ${gone.join(", ")}.`);
    } catch (e) {
      setSaving(null);
      setError(String(e));
    }
  }

  async function copy(code: string) {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      setError("");
    } catch {
      setError("Couldn't copy the code. Select it and press Ctrl+C.");
    }
  }

  return (
    <Dialog title={`Share ${pack.name}`} onClose={onClose}>
      {!shared && !error && <Progress label="Making the code" step={null} />}
      {shared && (
        <div className="share">
          <p>Send this code to a friend. They choose “Use a code” in Packyard and paste it.</p>
          <textarea
            aria-label="Code"
            readOnly
            rows={5}
            value={shared.code}
            onFocus={(e) => e.target.select()}
          />
          {shared.left_out.length > 0 && (
            <>
              <strong>Not in the code, because it isn't on Modrinth:</strong>
              <ul className="names">
                {shared.left_out.map((name, i) => (
                  <li key={i}>{name}</li>
                ))}
              </ul>
            </>
          )}
          {shared.off > 0 && (
            <p>What you switched off is left out, so your friend gets what you play.</p>
          )}
          <div className="share-file">
            <div>
              <strong>Or send a small file</strong>
              <p>
                Also has your mod settings, the picture, and mods that aren't on Modrinth. No worlds
                or keys.
              </p>
            </div>
            <button disabled={saving === "busy"} onClick={() => void save()}>
              {saving === "busy" ? "Saving…" : saving ? "Saved" : "Save as a file"}
            </button>
          </div>
        </div>
      )}
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      <div className="buttons" data-keep={saving === "busy" || undefined}>
        <button onClick={onClose}>Close</button>
        {shared && (
          <button className="primary" onClick={() => void copy(shared.code)}>
            {copied ? "Copied" : "Copy code"}
          </button>
        )}
      </div>
    </Dialog>
  );
}
