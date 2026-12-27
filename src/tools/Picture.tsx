import { art } from "./art";

/** The icon of a structure: out of the player's game, or else a drawing that comes with the app. */
export function Art({ name, icons }: { name: string; icons: Record<string, string> }) {
  if (icons[name]) return <img className="art game" src={icons[name]} alt="" draggable={false} />;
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
