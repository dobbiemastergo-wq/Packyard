import { Glyph } from "../icons";
import type { Dimension, Point } from "./api";
import { wayTo } from "./words";

/** What a right-clicked point of a map says about itself. */
export function SpotPopup(props: {
  at: Point;
  dimension: Dimension;
  /** Where the distance is counted from, and what is there. */
  from: Point;
  fromWhat: string;
  onClose: () => void;
  /** Marks the point in the minimap, where that can be done. */
  onSend?: () => void;
  sent?: string;
  onError: (error: unknown) => void;
}) {
  const [x, z] = props.at;
  /** Where the other side of a portal here is. */
  const across =
    props.dimension === "overworld"
      ? `Nether: X ${Math.floor(x / 8)}, Z ${Math.floor(z / 8)}`
      : props.dimension === "nether"
        ? `Overworld: X ${x * 8}, Z ${z * 8}`
        : undefined;
  const copy = (text: string) => void navigator.clipboard.writeText(text).catch(props.onError);
  return (
    <div className="popup">
      <div className="title">
        <h3>
          X {x}, Z {z}
        </h3>
        <button className="quiet" aria-label="Close" onClick={props.onClose}>
          <Glyph name="cross" />
        </button>
      </div>
      {across && <p>{across}</p>}
      <p>
        {wayTo(props.at, props.from)} of {props.fromWhat}
      </p>
      <div className="buttons">
        <button className="primary" onClick={() => copy(`/tp @s ${x} ~ ${z}`)}>
          <Glyph name="copy" />
          Copy /tp
        </button>
        <button onClick={() => copy(`${x} ${z}`)}>Copy X and Z</button>
        {props.onSend && <button onClick={props.onSend}>Send to minimap</button>}
      </div>
      {props.sent && <p role="status">{props.sent}</p>}
    </div>
  );
}
