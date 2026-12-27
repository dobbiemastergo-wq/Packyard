import { art } from "./art";

/** The icon of a structure: its picture on a badge of its own colour. */
export function Art({ name }: { name: string }) {
  const icon = art[name];
  return (
    <svg className="art" viewBox="0 0 32 32" aria-hidden="true" style={{ color: icon?.colour }}>
      <rect x="1" y="1" width="30" height="30" rx="9.5" fill="currentColor" stroke="#10181a" strokeWidth="1.6" />
      <rect x="2.6" y="2.6" width="26.8" height="26.8" rx="8" fill="none" stroke="#fff" strokeOpacity=".28" strokeWidth="1.2" />
      <g fill="#fff" dangerouslySetInnerHTML={{ __html: icon?.picture ?? "" }} />
    </svg>
  );
}
