import { useEffect, useState } from "react";
import { lookAtAccount, wearCape } from "../accounts/accounts";
import type { Account, Cape } from "../accounts/api";
import { Glyph } from "../icons";

/** The outside of a cape, which is a small part of its image. */
function CapePicture({ cape }: { cape: Cape }) {
  if (!cape.image) return <span className="cape blank" />;
  return (
    <span
      className="cape"
      style={{ backgroundImage: `url(data:image/png;base64,${cape.image})` }}
    />
  );
}

/** The capes that the account owns. Not shown if it has none, as most don't. */
export function Capes(props: { account: Account; onError: (error: unknown) => void }) {
  const { account, onError } = props;
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    // They can be changed elsewhere too. Without internet, what was known is shown.
    lookAtAccount(account.id).catch(() => {});
  }, [account.id]);
  if (!account.capes.length) return null;

  async function wear(cape: Cape | null) {
    setBusy(true);
    try {
      await wearCape(account.id, cape?.id ?? null);
    } catch (error) {
      onError(error);
    } finally {
      setBusy(false);
    }
  }
  const none = !account.capes.some((cape) => cape.worn);
  return (
    <section className="capes" aria-label={`${account.name}'s cape`}>
      <h2>{account.name}'s cape</h2>
      <div className="cape-choices">
        <button aria-pressed={none} disabled={busy || none} onClick={() => void wear(null)}>
          <span className="cape blank">
            <Glyph name="cross" />
          </span>
          None
        </button>
        {account.capes.map((cape) => (
          <button
            key={cape.id}
            aria-pressed={cape.worn}
            disabled={busy || cape.worn}
            onClick={() => void wear(cape)}
          >
            <CapePicture cape={cape} />
            {cape.name}
          </button>
        ))}
      </div>
    </section>
  );
}
