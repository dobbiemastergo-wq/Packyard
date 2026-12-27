import { art } from "./art";

/** The icon of a structure: a small model of it. */
export function Art({ name }: { name: string }) {
  const icon = art[name];
  return <svg className="art" viewBox={icon?.view} aria-hidden="true" dangerouslySetInnerHTML={{ __html: icon?.picture ?? "" }} />;
}
