import { type FormEvent, useState } from "react";
import type { ExpectPack } from "./App";
import * as api from "./api";
import { useFavourites } from "./favourites/favourites";
import { fitWords } from "./favourites/words";
import { startPack, useFit } from "./favourites/start";
import { useLoaderVersion } from "./LoaderVersion";
import { Dialog, Problem } from "./ui";
import { useLoaders } from "./useLoaders";
import { VersionFields } from "./VersionFields";

export function CreatePack(props: {
  onClose: () => void;
  onCreated: (pack: api.Pack) => void;
  expectPack: ExpectPack;
}) {
  const [name, setName] = useState("");
  const [minecraft, setMinecraft] = useState("");
  const [picked, setPicked] = useState<api.Loader>("fabric");
  const [withFavourites, setWithFavourites] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const { loader, exists, checking } = useLoaders(minecraft, picked);
  const [loaderVersion, setLoaderVersion] = useLoaderVersion(minecraft, loader);
  const favourites = useFavourites();
  const { fit, error: fitError } = useFit(favourites, minecraft, loader);
  const fitting = fit && favourites.filter((f) => fit.has(f.project_id));

  // What the pack is called if the field is left empty.
  const usual = minecraft ? `${api.loaderNames[loader]} ${minecraft}` : "";

  async function submit(event: FormEvent) {
    event.preventDefault();
    const called = name.trim() || usual;
    // If it isn't known what fits, making the pack leaves out what doesn't.
    const items = withFavourites ? (fitting ?? favourites) : [];
    if (items.length) {
      startPack(props.expectPack, called, minecraft, loader, items, loaderVersion || undefined);
      props.onClose();
      return;
    }
    setBusy(true);
    setError("");
    try {
      props.onCreated(await api.createPack(called, minecraft, loader, loaderVersion || undefined));
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }

  return (
    <Dialog title="New pack" onClose={props.onClose}>
      <form onSubmit={(e) => void submit(e)}>
        <label>
          Name
          <input value={name} placeholder={usual} onChange={(e) => setName(e.target.value)} maxLength={80} autoFocus />
        </label>
        <VersionFields
          minecraft={minecraft}
          loader={loader}
          exists={exists}
          loaderVersion={loaderVersion}
          onMinecraft={(version) => {
            setMinecraft(version);
            setError("");
          }}
          onLoader={setPicked}
          onLoaderVersion={(version) => {
            setLoaderVersion(version);
            setError("");
          }}
          onError={(e) => setError(String(e))}
        />
        {favourites.length > 0 && (
          <label className="add-favourites">
            <input
              type="checkbox"
              checked={withFavourites}
              onChange={(e) => setWithFavourites(e.target.checked)}
            />
            Add my favourites
            <span>
              {fitError
                ? "What doesn't fit is left out"
                : fitWords(favourites, fit, `${api.loaderNames[loader]} ${minecraft}`)}
            </span>
          </label>
        )}
        {error && (
          <p className="error" role="alert">
            <Problem text={error} />
          </p>
        )}
        <div className="buttons" data-keep={busy || undefined}>
          <button type="button" onClick={props.onClose}>
            Cancel
          </button>
          <button className="primary" disabled={busy || checking || !minecraft}>
            {busy ? "Creating…" : checking ? "Checking loaders…" : "Create pack"}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
