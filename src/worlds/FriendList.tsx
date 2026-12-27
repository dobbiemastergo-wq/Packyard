import { type FormEvent, useEffect, useState } from "react";
import * as api from "./api";
import { Problem } from "../ui";

/** The player's friends, which are the same in every pack. */
export function FriendList({ onCount }: { onCount?: (count: number) => void }) {
  const [friends, setFriends] = useState<api.Friend[] | null>(null);
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function change(action: () => Promise<api.Friend[]>) {
    setBusy(true);
    setError("");
    try {
      const all = await action();
      setFriends(all);
      onCount?.(all.length);
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => void change(api.listFriends), []);

  async function add(event: FormEvent) {
    event.preventDefault();
    const wanted = name.trim();
    if (wanted && (await change(() => api.addFriend(wanted)))) setName("");
  }

  return (
    <div className="friends">
      <form onSubmit={(event) => void add(event)}>
        <input
          aria-label="Minecraft name of a friend"
          placeholder="Minecraft name of a friend"
          value={name}
          maxLength={16}
          spellCheck={false}
          autoComplete="off"
          onChange={(e) => setName(e.target.value)}
        />
        <button disabled={busy || !name.trim()}>Add friend</button>
      </form>
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      {friends && friends.length > 0 && (
        <ul aria-label="Your friends">
          {friends.map((friend) => (
            <li key={friend.uuid}>
              <strong>{friend.name}</strong>
              <button
                className="quiet"
                aria-label={`Remove ${friend.name}`}
                disabled={busy}
                onClick={() => void change(() => api.removeFriend(friend.uuid))}
              >
                Remove
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
