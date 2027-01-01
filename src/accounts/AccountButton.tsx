import { useEffect, useState } from "react";
import { Glyph } from "../icons";
import { Problem, Progress } from "../ui";
import { cancelSignIn, chooseAccount, inUse, loadAccounts, signIn, signOut, useAccounts } from "./accounts";
import "./accounts.css";
import type { Account } from "./api";

const problems = {
  sign_in: "Sign-in expired",
  not_owned: "Doesn't own Minecraft",
};

/** The front of a skin's head, with its hat over it. */
export function Face({ skin }: { skin: string | null }) {
  if (!skin) return <span className="face blank"><Glyph name="player" /></span>;
  const image = `url(data:image/png;base64,${skin})`;
  return <span className="face" style={{ backgroundImage: `${image}, ${image}` }} />;
}

/** The button at the top of the app, with the accounts that it opens. */
export function AccountButton({ onError }: { onError: (error: unknown) => void }) {
  // Stays once it has been shown: taken away as it closes, the box would shrink to nothing first.
  const [opened, setOpened] = useState(false);
  const all = useAccounts();
  const account = inUse(all);
  useEffect(() => {
    loadAccounts().catch(onError);
  }, [onError]);
  return (
    <>
      <button
        className="account-button"
        popoverTarget="accounts"
        aria-label={account ? `Account: ${account.name}` : "Sign in"}
        title={account?.name}
      >
        {account ? <Face skin={account.skin} /> : <Glyph name="player" />}
        <span className="wide">{account?.name ?? "Sign in"}</span>
        {account?.problem && <span className="badge bad">!</span>}
      </button>
      <section
        id="accounts"
        popover="auto"
        className="downloads accounts"
        aria-label="Accounts"
        onToggle={(event) => event.newState === "open" && setOpened(true)}
      >
        {opened && (
          <>
            <div className="heading">
              <h2>Accounts</h2>
            </div>
            {all.accounts.length === 0 && (
              <p>Sign in with the Microsoft account that you bought Minecraft with. Then Play starts the game right away, without the Minecraft Launcher.</p>
            )}
            <ul>
              {all.accounts.map((one) => (
                <Row key={one.id} account={one} chosen={one === account} onError={onError} />
              ))}
            </ul>
            {all.failed && (
              <p className="error" role="alert">
                <Problem text={all.failed} />
              </p>
            )}
            {all.signingIn ? (
              <div className="signing-in">
                <Progress label="Sign in on the page in your browser" step={null} />
                <div className="buttons">
                  <button onClick={() => void signIn()}>Open the page again</button>
                  <button className="quiet" onClick={() => void cancelSignIn().catch(onError)}>
                    Cancel
                  </button>
                </div>
              </div>
            ) : (
              <button
                className={all.accounts.length ? "" : "primary"}
                onClick={() => void signIn()}
              >
                {all.accounts.length ? "Add another account" : "Sign in with Microsoft"}
              </button>
            )}
          </>
        )}
      </section>
    </>
  );
}

function Row(props: { account: Account; chosen: boolean; onError: (error: unknown) => void }) {
  const { account, chosen, onError } = props;
  const { id, name, problem } = account;
  return (
    <li>
      <button
        className="choose"
        aria-pressed={chosen}
        onClick={() => void chooseAccount(id).catch(onError)}
      >
        <Face skin={account.skin} />
        <span className="what">
          <strong>{name}</strong>
          {problem ? (
            <span className="problem">{problems[problem]}</span>
          ) : (
            chosen && <span>In use</span>
          )}
        </span>
        {chosen && !problem && <Glyph name="check" />}
      </button>
      {problem === "sign_in" && (
        <button aria-label={`Sign in again: ${name}`} onClick={() => void signIn()}>
          Sign in
        </button>
      )}
      <button
        className="quiet"
        aria-label={`Sign out: ${name}`}
        onClick={() => void signOut(id).catch(onError)}
      >
        Sign out
      </button>
    </li>
  );
}
