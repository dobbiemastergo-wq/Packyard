import { loaderNames, type Pack } from "./api";
import type { StandIns } from "./contentApi";
import { Dialog, Icon } from "./ui";

const count = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });

/** What the player should know before using one, wherever it is offered. */
export function PortWarning({ original, ports }: { original: string; ports: { author: string }[] }) {
  return (
    <p className="port-warning">
      {ports.length === 1
        ? `This is not the original ${original}. It's a community version by ${ports[0]!.author}: it may be unofficial, behave differently and have its own bugs.`
        : `These are not the original ${original}. Community versions may be unofficial, behave differently and have their own bugs. Check who made the one you pick.`}
    </p>
  );
}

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
        {missing.title} has no version for {loaderNames[pack.loader]} {pack.minecraft}.{" "}
        {ports.length === 1 ? "A community version works" : "Community versions work"} in its place,
        also for the mods that need it.
      </p>
      <PortWarning original={missing.title} ports={ports} />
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
