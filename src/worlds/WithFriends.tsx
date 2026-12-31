import { useState } from "react";
import type { Notice } from "../App";
import type { Pack } from "../api";
import type { World } from "../history/api";
import { openLink } from "../modPage/api";
import { pickText, prepareToPlay, startingText } from "../PlayButton";
import { Dialog, Problem } from "../ui";
import { playWithFriends } from "./api";
import { FriendList } from "./FriendList";

const E4MC = "qANg5Jrr";

/** Asks who may join, and then plays the world with e4mc in the pack. */
export function WithFriends(props: {
  pack: Pack;
  world: World;
  /** Runs this once the official launcher is closed. */
  whenClosed: (go: () => void) => Promise<void>;
  onChange: (pack: Pack) => void;
  onNotice: (notice: Notice) => void;
  onClose: () => void;
}) {
  const { pack, world } = props;
  const [anyone, setAnyone] = useState(!world.can_lock);
  const [friends, setFriends] = useState<number | null>(null);
  const [error, setError] = useState("");
  const hasMod = pack.files.some((file) => file.project_id === E4MC);

  function play() {
    props.onClose();
    void props.whenClosed(() =>
      prepareToPlay(pack, {
        work: (onStep) => playWithFriends(pack.id, world.folder, anyone, onStep),
        done: ({ pack: changed, installation, started, straight }) => {
          props.onChange(changed);
          const open = straight ? "" : ` Open ${world.name} there.`;
          const start = started
            ? `${startingText}${open}`
            : installation
              ? pickText(installation)
              : `The Minecraft Launcher is opening with ${pack.name} selected. Press Play there and open ${world.name}.`;
          const text = `${start} In the world, press Esc and choose Open to LAN. The address for your friends appears in the chat.`;
          props.onNotice({ text, stay: true });
        },
      }),
    );
  }

  return (
    <div className="with-friends">
      <Dialog title={`Play ${world.name} with friends`} onClose={props.onClose}>
        <p>
          Friends can join from anywhere while the world is open. This uses{" "}
          <button
            className="link"
            onClick={() =>
              void openLink("https://modrinth.com/mod/e4mc").catch((e) => setError(String(e)))
            }
          >
            e4mc
          </button>
          , a free mod by someone else, and its servers.
          {!hasMod && " Packyard adds it to this pack."}
        </p>
        {world.can_lock ? (
          <fieldset>
            <legend>Who can join</legend>
            <div className="choices">
              <label className="choice">
                <input type="radio" checked={!anyone} onChange={() => setAnyone(false)} />
                <strong>Only my friends</strong>
                <span>The names on your list</span>
              </label>
              <label className="choice">
                <input type="radio" checked={anyone} onChange={() => setAnyone(true)} />
                <strong>Anyone</strong>
                <span>Whoever has the address can try to join</span>
              </label>
            </div>
          </fieldset>
        ) : (
          <p className="careful">
            On Minecraft {pack.minecraft} this can't be locked to your friends. Anyone who has the
            address can try to join.
          </p>
        )}
        {!anyone && (
          <>
            <FriendList onCount={setFriends} />
            <p className={friends === 0 ? "careful" : undefined}>
              {friends === 0
                ? "Nobody can join yet. Add your friends first."
                : "For all your packs. Changes count the next time you open a world."}
            </p>
          </>
        )}
        <h3>In the game</h3>
        <ol>
          <li>In your world, press Esc and choose Open to LAN.</li>
          <li>An address appears in the chat. Send it to your friends.</li>
          <li>
            They join it as a server. They need the same mods, so send them the code from Share too.
          </li>
        </ol>
        {error && (
          <p className="error" role="alert">
            <Problem text={error} />
          </p>
        )}
        <div className="buttons">
          <button onClick={props.onClose}>Cancel</button>
          <button className="primary" onClick={play}>
            Play
          </button>
        </div>
      </Dialog>
    </div>
  );
}
