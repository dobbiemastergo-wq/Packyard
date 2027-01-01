import { useState } from "react";
import { Glyph } from "../icons";
import type { VersionChoice } from "./api";
import { RichText } from "./RichText";

const PAGE = 15;
const types = { release: "Release", beta: "Beta", alpha: "Alpha" };

export const day = (date: string) =>
  new Date(date).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" });

export function Versions(props: {
  /** What all of them are for, or else what they are versions of. */
  target?: string;
  of?: string;
  versions: VersionChoice[] | null;
  /** The version in the pack. */
  current: string | null;
  busy: boolean;
  /** The version that is being installed. */
  installing: string | null;
  /** What else to say about one. */
  about?: (version: VersionChoice) => string;
  onChoose: (version: VersionChoice) => void;
  source: string | null | undefined;
  onLink: (link: string) => void;
}) {
  const { target, versions, current } = props;
  const [shown, setShown] = useState(PAGE);
  if (!versions) return <p className="none">Loading versions…</p>;
  if (!versions.length) return <p className="none">There is no version {target ? `for ${target}` : "to install yet"}.</p>;
  return (
    <>
      <p className="versions-for">{props.of ? `Versions of ${props.of}` : `Versions for ${target}`}, newest first.</p>
      <ul className="versions">
        {versions.slice(0, shown).map((version) => (
          <li key={version.id}>
            <div className="version-row">
              <div className="what">
                <strong>{version.version_number}</strong>
                <span>
                  <span className={`channel ${version.version_type}`}>
                    {types[version.version_type] ?? version.version_type}
                  </span>
                  {" · "}
                  {day(version.date_published)}
                  {props.about && ` · ${props.about(version)}`}
                </span>
              </div>
              {version.id === current ? (
                <span className="in-pack">
                  <Glyph name="check" />
                  In your pack
                </span>
              ) : (
                <button
                  aria-label={`Install ${version.version_number}`}
                  disabled={props.busy}
                  onClick={() => props.onChoose(version)}
                >
                  {version.id === props.installing ? "Installing…" : "Install"}
                </button>
              )}
            </div>
            {version.changelog && <Changelog {...props} text={version.changelog} />}
          </li>
        ))}
      </ul>
      {versions.length > shown && (
        <button className="more" onClick={() => setShown(shown + PAGE)}>
          Show more
        </button>
      )}
    </>
  );
}

function Changelog(props: {
  text: string;
  source: string | null | undefined;
  onLink: (link: string) => void;
}) {
  // Stays once it has been shown: taken away as it closes, the box would shrink to nothing first.
  const [opened, setOpened] = useState(false);
  return (
    <details onToggle={(event) => event.currentTarget.open && setOpened(true)}>
      <summary>What changed</summary>
      {opened && <RichText text={props.text} source={props.source} onLink={props.onLink} />}
    </details>
  );
}
