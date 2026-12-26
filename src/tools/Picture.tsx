import { art } from "./art";

/** A small picture in the style of the game. */
export function Art({ name }: { name: string }) {
  return (
    <svg
      className="art"
      viewBox="-1 -1 18 18"
      shapeRendering="crispEdges"
      aria-hidden="true"
      dangerouslySetInnerHTML={{ __html: art[name] ?? "" }}
    />
  );
}
