import { type Loader, loaderNames } from "./api";
import { LoaderVersion } from "./LoaderVersion";
import { MinecraftVersion } from "./MinecraftVersion";
import { loaderChoices } from "./useLoaders";

/**
 * Chooses the Minecraft version, the mod loader and its version. Making a pack and
 * changing one both use this, so that they look and behave the same.
 */
export function VersionFields(props: {
  minecraft: string;
  /** What the pack has now, if there is one yet. */
  current?: { minecraft: string; loader: Loader; loader_version: string };
  autoFocus?: boolean;
  loader: Loader;
  /** Whether the Minecraft version has a loader. */
  exists: (loader: Loader) => boolean;
  loaderVersion: string;
  onMinecraft: (version: string) => void;
  onLoader: (loader: Loader) => void;
  onLoaderVersion: (version: string) => void;
  onError: (error: unknown) => void;
}) {
  const { minecraft, current, loader, exists } = props;
  const unchanged = current?.minecraft === minecraft && current.loader === loader;
  return (
    <>
      <MinecraftVersion
        value={minecraft}
        current={current?.minecraft}
        autoFocus={props.autoFocus}
        onChange={props.onMinecraft}
        onError={props.onError}
      />
      <fieldset>
        <legend>Mod loader</legend>
        <div className="choices">
          {loaderChoices.map((c) => (
            <label key={c.loader} className="choice">
              <input
                type="radio"
                name="loader"
                checked={loader === c.loader}
                disabled={!exists(c.loader)}
                onChange={() => props.onLoader(c.loader)}
              />
              <strong>{loaderNames[c.loader]}</strong>
              <span>{exists(c.loader) ? c.hint : `Not made for ${minecraft}`}</span>
            </label>
          ))}
        </div>
      </fieldset>
      <LoaderVersion
        minecraft={minecraft}
        loader={loader}
        value={props.loaderVersion}
        current={unchanged ? current.loader_version : undefined}
        onChange={props.onLoaderVersion}
      />
    </>
  );
}
