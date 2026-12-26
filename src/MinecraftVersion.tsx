import { useEffect, useRef, useState } from "react";
import { aprilFoolsVersions, minecraftVersions } from "./api";

const isRelease = (version: string) => /^[\d.]+$/.test(version);

/** Chooses a Minecraft version. Snapshots and April Fools versions only show when asked for. */
export function MinecraftVersion(props: {
  value: string;
  /** What the pack has now, which is always in the list. */
  current?: string;
  autoFocus?: boolean;
  onChange: (version: string) => void;
  onError: (error: unknown) => void;
}) {
  const { value, current } = props;
  const [snapshots, setSnapshots] = useState(current !== undefined && !isRelease(current));
  const [jokes, setJokes] = useState(false);
  const [versions, setVersions] = useState<string[]>(current ? [current] : []);
  const latest = useRef(props);
  latest.current = props;

  useEffect(() => {
    let wanted = true;
    (jokes ? aprilFoolsVersions() : minecraftVersions(snapshots)).then(
      (all) => {
        if (!wanted) return;
        const { value, current, onChange } = latest.current;
        // What the pack has now stays, but must not be what turns up first.
        const list = current && !all.includes(current) ? [...all, current] : all;
        setVersions(list);
        if (!list.includes(value)) onChange(list[0] ?? "");
      },
      (error) => wanted && latest.current.onError(error),
    );
    return () => {
      wanted = false;
    };
  }, [snapshots, jokes]);

  return (
    <div className="minecraft-version">
      <label>
        Minecraft version
        <select
          value={value}
          autoFocus={props.autoFocus}
          onChange={(e) => props.onChange(e.target.value)}
        >
          {versions.map((v) => (
            <option key={v}>{v}</option>
          ))}
        </select>
      </label>
      <label className="check">
        <input
          type="checkbox"
          checked={snapshots}
          onChange={(e) => {
            setSnapshots(e.target.checked);
            setJokes(false);
          }}
        />
        Show snapshots
      </label>
      <label className="check">
        <input
          type="checkbox"
          checked={jokes}
          onChange={(e) => {
            setJokes(e.target.checked);
            setSnapshots(false);
          }}
        />
        Show only April Fools versions
      </label>
      {value && !isRelease(value) && (
        <p>This is a test version of Minecraft. Few mods work in it, and worlds can break.</p>
      )}
    </div>
  );
}
