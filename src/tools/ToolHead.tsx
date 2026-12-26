import { Glyph } from "../icons";

/** The way back to the tools, and the name of this one. */
export function ToolHead(props: { title: string; onBack: () => void }) {
  return (
    <>
      <button className="quiet back" onClick={props.onBack}>
        <Glyph name="back" />
        Tools
      </button>
      <h1>{props.title}</h1>
    </>
  );
}
