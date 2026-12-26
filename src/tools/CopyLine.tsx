import { useState } from "react";

/** A command, and a button to take it to the game. */
export function CopyLine(props: { text: string; onError: (error: unknown) => void }) {
  const [copied, setCopied] = useState("");
  const copy = () => navigator.clipboard.writeText(props.text).then(() => setCopied(props.text), props.onError);
  return (
    <div className="tool-command">
      <code>{props.text}</code>
      <button className="primary" onClick={copy}>
        {copied === props.text ? "Copied" : "Copy"}
      </button>
    </div>
  );
}
