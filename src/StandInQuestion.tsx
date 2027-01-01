import { loaderNames, type Pack } from "./api";
import type { StandIns } from "./contentApi";
import { Dialog, Icon } from "./ui";

const count = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });

/** Asked when a mod that is needed has no version for the pack, but a community one does. */
export function StandInQuestion(props: {
  pack: Pack;
  standIns: StandIns;
  onUse: (port: StandIns["ports"][number]) => void;
  onClose: () => void;
}) {
  const { pack, standIns, onUse, onClose } = props;
  const { missing, ports } = standIns;
  return (
    <Dialog title="Use a community version?" onClose={onClose}>
      <p>
        {missing.title} has no version for {loaderNames[pack.loader]} {pack.minecraft}. Others made{" "}
        {ports.length === 1 ? "one that works" : "ones that work"} in its place, also for the mods
        that need it.
      </p>
      <ul className="list stand-ins">
        {ports.map((port) => (
          <li key={port.id}>
            <Icon url={port.icon_url} title={port.title} />
            <div className="what">
              <strong>{port.title}</strong>
              <span className="description">{port.description}</span>
              <span>
                By {port.author} · {count.format(port.downloads)} downloads
              </span>
            </div>
            <button className="primary" onClick={() => onUse(port)}>
              Use this
            </button>
          </li>
        ))}
      </ul>
      <div className="buttons">
        <button onClick={onClose}>Cancel</button>
      </div>
    </Dialog>
  );
}
