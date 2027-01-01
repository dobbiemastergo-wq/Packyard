const shapes = {
  play: <path d="M8 5.5v13l10.5-6.5z" fill="currentColor" />,
  stop: <rect x="6.5" y="6.5" width="11" height="11" rx="2.5" fill="currentColor" />,
  plus: <path d="M12 5v14M5 12h14" />,
  import: <path d="M12 4v11M7 11l5 5 5-5M5 20h14" />,
  export: <path d="M12 20V8M7 12l5-5 5 5M5 4h14" />,
  share: <path d="M8.5 10.5 15.5 6.5M8.5 13.5l7 4M8.5 12a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0ZM20.5 5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0ZM20.5 19a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0Z" />,
  back: <path d="M14.5 5.5 8 12l6.5 6.5" />,
  forward: <path d="M9.5 5.5 16 12l-6.5 6.5" />,
  search: <path d="M17 11a6 6 0 1 1-12 0 6 6 0 0 1 12 0ZM20 20l-4.5-4.5" />,
  check: <path d="M5 12.5 9.5 17 19 7.5" />,
  warning: <path d="M12 6v7.5M12 17.5v.1" />,
  player: <path d="M8 4h8v8H8zM5 20v-1a3 3 0 0 1 3-3h8a3 3 0 0 1 3 3v1" />,
  undo: <path d="M8 5 4 9l4 4M4 9h10a5 5 0 0 1 0 10H9" />,
  redo: <path d="m16 5 4 4-4 4M20 9H10a5 5 0 0 0 0 10h5" />,
  draw: <path d="m5 19 1-4L16.5 4.5l3 3L9 18z" />,
  fill: <path d="m5 12 7-7 7 7-7 7zM5 12h14" />,
  pick: <path d="m5 19 8-8M11 7l6 6M14 10l3.5-5L19 6.5 14 10" />,
  erase: <path d="M4 15 14 5l6 6-8 8H8zM9 10l6 6" />,
  lighten: <path d="M16 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0ZM12 3v1.5M12 19.5V21M3 12h1.5M19.5 12H21" />,
  darken: <path d="M19 14.5A7.5 7.5 0 1 1 9.5 5a6 6 0 0 0 9.5 9.5Z" />,
  clock: <path d="M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 7v5l3.5 2" />,
  swap: <path d="M4 8h15M15 4l4 4-4 4M20 16H5M9 12l-4 4 4 4" />,
  bolt: <path d="M13 3 5.5 13.5H11L10 21l8-11h-6z" />,
  heart: <path d="M12 19.5 4.8 12.3a4.4 4.4 0 0 1 6.2-6.2l1 1 1-1a4.4 4.4 0 0 1 6.2 6.2z" />,
  filter: <path d="M4 7h16M7 12h10M10 17h4" />,
  more: <path d="M6 12v.1M12 12v.1M18 12v.1" strokeWidth="3.4" />,
  copy: <path d="M9 9h11v11H9zM5 15H4V4h11v1" />,
  bin: <path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13" />,
  folder: <path d="M4 6h6l2 3h8v10H4z" />,
  pin: <path d="M9 4h6l-1 6 3 3v2H7v-2l3-3zM12 15v6" />,
  lift: <path d="M12 19V6M6 11.5 12 5.5l6 6" />,
  lower: <path d="M12 5v13M6 12.5l6 6 6-6" />,
  unfold: <path d="m6.5 9.5 5.5 5.5 5.5-5.5" />,
  cross: <path d="m6.5 6.5 11 11M17.5 6.5l-11 11" />,
};

export function Glyph({ name }: { name: keyof typeof shapes }) {
  return (
    <svg className="glyph" viewBox="0 0 24 24" aria-hidden>
      {shapes[name]}
    </svg>
  );
}

/** Drawn here, not loaded as an image, because the app's security policy blocks inlined images. */
export function Logo() {
  return (
    <svg className="logo" viewBox="0 0 64 64" aria-hidden>
      <path fillRule="evenodd" d="M11 9h40v35H21v13H11Zm5 3v29h30V12Z" />
      <path className="piece" d="M27.5 23h7v7h-7Z" />
    </svg>
  );
}
