/**
 * The icons of the structures: a badge in a colour of its own, with a white picture on it, so
 * that each can be told apart by colour and by shape on any biome.
 *
 * Drawn on 32 by 32. `currentColor` is the badge's colour, for details cut out of the picture.
 */
const cut = 'fill="currentColor"';
const line = (d: string, width: number, colour = "#fff") =>
  `<path d="${d}" fill="none" stroke="${colour}" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round"/>`;
const path = (d: string, extra = "") => `<path d="${d}" ${extra}/>`;

/** A portal's frame, block by block: some are gone, and one has fallen beside it. */
const blocks = [[0, 0], [1, 0], [2, 0], [0, 1], [3, 1], [0, 2], [0, 3], [3, 3], [0, 4], [1, 4], [2, 4], [3, 4]];
const portal =
  path("M11.500 11h7v13h-7z", 'fill="#e9a6ff" opacity=".55"') +
  blocks.map(([x, y]) => `<rect x="${6.5 + x * 4.6}" y="${4.5 + y * 4.6}" width="4.3" height="4.3" rx=".8"/>`).join("") +
  '<rect x="23" y="11" width="4.3" height="4.3" rx=".8" transform="rotate(24 25 13)" opacity=".75"/>';

export const art: Record<string, { colour: string; picture: string }> = {
  village: {
    colour: "#c0661f",
    picture:
      path("M5.5 16 11 10.5l5.5 5.5H15v9H7v-9z", 'opacity=".72"') +
      path("M12 17.5 19.5 10l7.5 7.5h-2V26H14v-8.500z") +
      path("M18 26v-5h3v5z", cut),
  },
  outpost: {
    colour: "#55636f",
    picture:
      path("M8 9.500 16 5l8 4.500V11H8zM9 16.500h14v2.500H9z") +
      line("M11 11v5.500M21 11v5.500M16 11v5.500", 1.8) +
      line("M11.500 19 9 26.500M20.500 19l2.500 7.500M11 23.500h10", 2.2),
  },
  mansion: {
    colour: "#7c3a2d",
    picture:
      path("M5 15l3-4h4.500L16 7l3.500 4H24l3 4h-1.500v11h-19V15z") +
      path("M9 17h3v3H9zM20 17h3v3h-3zM14.500 13.500h3v3h-3zM14 26v-5.500a2 2 0 014 0V26z", cut),
  },
  camp: {
    colour: "#4b7a46",
    picture:
      path("M16 8 27 25H5z") +
      path("M16 15l5 10H11z", cut) +
      line("M13.500 5.500 16 8.500l2.500-3", 1.8),
  },
  desert: {
    colour: "#c4921c",
    picture:
      path("M5 26v-4h3v-4h3v-4h3v-4h4v4h3v4h3v4h3v4z") +
      path("M13.500 26v-5h5v5z", cut) +
      '<circle cx="24" cy="9" r="2.6"/>',
  },
  jungle: {
    colour: "#2f7436",
    picture:
      path("M5 26v-6h4v-6h3V8h8v6h3v6h4v6z") +
      path("M14 11h4v3h-4zM14 26v-5h4v5z", cut) +
      line("M9 14.500v3.500M23 20.500V24M11.500 20.500V23", 1.5, "currentColor"),
  },
  igloo: {
    colour: "#3f93bd",
    picture:
      path("M5 24.500a11 12 0 0122 0z") +
      line("M7 19.500h18M11 15h10M16 12.500V15M12 15v4.500M20 15v4.500", 1.1, "currentColor") +
      path("M12 25v-3.500a4 4 0 018 0V25z", 'fill="currentColor" stroke="#fff" stroke-width="1.6"'),
  },
  hut: {
    colour: "#5b4590",
    picture:
      path("M24.500 8.500C21 5 17 4.500 15.500 7L9.500 21.500h13L18.500 10c2-1.500 4-1.500 6-1.500z") +
      path("M3.500 23c3-2 7-2.500 12.500-2.500s9.500.5 12.500 2.500c-2.500 2.500-7 3.800-12.500 3.800S6 25.500 3.500 23z") +
      path("M11.600 16.500h8.800l1.200 3.500H10.200z", cut) +
      path("M14 16.300h4.200v4H14z", 'fill="#ffd34d" stroke="currentColor" stroke-width="1"'),
  },
  portal: { colour: "#8a3fb5", picture: portal },
  stronghold: {
    colour: "#1f7a5c",
    picture:
      path("M3.500 16C7 9.500 11 7.500 16 7.500s9 2 12.500 8.500c-3.500 6.500-7.500 8.500-12.500 8.500S7 22.500 3.500 16z") +
      `<circle cx="16" cy="16" r="6.6" ${cut}/>` +
      path("M16 10.500c3.200 3.500 3.200 7.500 0 11-3.200-3.500-3.200-7.500 0-11z", 'fill="#d5ff9a"') +
      '<circle cx="12.9" cy="13" r="1.4"/>',
  },
  mineshaft: {
    colour: "#6f6154",
    picture:
      line("M20.500 11.500 8 24", 3.4) +
      path("M10.500 6.500c6-1.500 11.500.5 14.500 4.500 2 3 2.500 7 1.500 10.500-1.500-4-3.500-6.500-6-8.500s-6-4.500-10-6.500z"),
  },
  city: {
    colour: "#0f3f4d",
    picture:
      path("M5 6c5 0 7.500 2.500 7.500 6.500h7C19.500 8.500 22 6 27 6c0 5-1.500 8.500-4.500 10v7a3 3 0 01-3 3h-7a3 3 0 01-3-3v-7C6.500 14.500 5 11 5 6z") +
      path("M12.500 17.500h2.500v2.500h-2.500zM17 17.500h2.500v2.500H17z", 'fill="#19d3da"') +
      line("M13 23h6", 1.5, "currentColor"),
  },
  trial: {
    colour: "#b3562f",
    picture:
      path("M11 5.500l6.500 6.500-6.500 6.500L4.500 12zM11 9.500 8.500 12l2.500 2.500 2.500-2.500z", 'fill-rule="evenodd"') +
      line("M15 16l10.500 10.500M20.500 21.500l3-3M24 25l3-3", 2.8),
  },
  trail: {
    colour: "#9a5a3c",
    picture:
      path("M11.500 6h9v3h-1.500v2c4 1.500 6 4.500 6 8 0 3-1.500 5.500-3.500 7h-11C8.500 24.500 7 22 7 19c0-3.500 2-6.500 6-8V9h-1.500z") +
      line("M9 17.500h14", 1.4, "currentColor") +
      path("M16 19.500l2.500 2.500-2.500 2.500-2.500-2.500z", cut),
  },
  treasure: {
    colour: "#b23a3a",
    picture:
      path("M6 14c0-4 2.500-6 5-6h10c2.500 0 5 2 5 6v1H6zM6 16.500h20V25H6z") +
      path("M13.500 13h5v7h-5z", 'fill="#ffd34d" stroke="currentColor" stroke-width="1.4"'),
  },
  monument: {
    colour: "#13808a",
    picture:
      line("M16 9v17.500M8.500 8.500V13c0 3.500 3 5 7.500 5s7.500-1.500 7.500-5V8.500", 2.5) +
      path("M16 3.500 19 9h-6zM8.500 4.500 11 9.500H6zM23.500 4.500 26 9.500h-5z"),
  },
  oceanruin: {
    colour: "#3567b8",
    picture:
      path("M7 8h6v2h-1v11H8V10H7zM19 14l2-2 1.500 2 2.500-1v2h-1v6h-4v-6h-1z") +
      line("M5 24.500c2.700-2.500 4.600-2.500 7.300 0s4.600 2.500 7.400 0 4.600-2.500 7.300 0", 2.2),
  },
  shipwreck: {
    colour: "#2e5578",
    picture:
      path("M4.500 17.500 12 19l2-2.500 2.500 3L27 15.500l-3.500 8h-15z") +
      line("M15 17 12.500 5.500", 1.9) +
      path("M13.500 6.500 23 10l-8 3.500-.5-2.500 2.500-1z") +
      line("M5 26.500c2.700-2 4.600-2 7.300 0s4.600 2 7.400 0 4.600-2 7.3 0", 1.7),
  },
  well: {
    colour: "#a9803f",
    picture:
      path("M8 9.500 16 5l8 4.500V12H8zM6.500 19h19v7h-19z") +
      line("M10.500 12v7M21.500 12v7", 2.2) +
      path("M10 19h12v2.500H10z", 'fill="#3fa7e0"'),
  },
  geode: {
    colour: "#8653c4",
    picture:
      path("M16 4.500l4.500 6V24h-9V10.500z") +
      path("M5 14l5 2 2 8H7zM27 14l-5 2-2 8h5z", 'opacity=".75"') +
      line("M16 6v18", 1.1, "currentColor") +
      path("M5 24h22v2.500H5z"),
  },
  slime: {
    colour: "#479c34",
    picture:
      '<rect x="6" y="7" width="20" height="19" rx="4"/>' +
      path("M9.500 13h4.500v4.500H9.500zM18 13h4.500v4.500H18zM15 20.500h3.500V23H15z", cut),
  },
  fortress: {
    colour: "#8f2b2b",
    picture: path(
      "M5 26V8h3v2.500h2V8h3v6h6V8h3v2.500h2V8h3v18h-6v-3.500a4 4 0 00-8 0V26z",
    ),
  },
  bastion: {
    colour: "#38333f",
    picture:
      path("M9 9h14v3l4.500 1.500V20L25 22.500 23 20v5H9v-5l-2 2.500L4.500 20v-6.500L9 12z", 'fill="#f0b9a0"') +
      path("M11 14.500h3V17h-3zM18 14.500h3V17h-3z", cut) +
      path("M12.500 19h7v5h-7z", 'fill="#fbd5c2"') +
      path("M13.800 20.500h1.700v2h-1.7zM16.500 20.500h1.700v2h-1.700z", cut) +
      path("M10.500 21h2v4h-2zM19.500 21h2v4h-2z"),
  },
  fossil: {
    colour: "#6b5043",
    picture:
      line("M16 7v19", 3) +
      line("M7 14c1-6 17-6 18 0M8 20c1-5.500 15-5.500 16 0M10.500 25.500c1-4 10-4 11 0", 2.3),
  },
  netherportal: { colour: "#8a3fb5", picture: portal },
  endcity: {
    colour: "#9a63a8",
    picture:
      path(
        "M15.200 3h1.600v4h-1.600zM9 7h14l-1.500 2.500h-11zM11 9.500h10V15H11zM9.500 15h13v2.200h-13zM13 17.200h6V27h-6zM7 27h18v1.800H7zM6.500 12.500H8V17H6.500zM24 12.500h1.5V17H24zM6.500 16h3v1.200h-3zM22.500 16h3v1.200h-3z",
        'fill="#f6f0c4"',
      ) +
      path("M14.600 14.500v-2a1.400 1.400 0 012.8 0v2zM14.600 27v-4a1.400 1.400 0 012.8 0v4z", cut),
  },
  gateway: {
    colour: "#1d2547",
    picture:
      path("M16 4l8 6.500h-5.500v-2h-5v2H8zM16 28l-8-6.500h5.500v2h5v-2H24z", 'fill="#b9b6d6"') +
      path("M16 9.500l1.800 4.700 4.700 1.800-4.700 1.800-1.800 4.700-1.8-4.700L9.500 16l4.700-1.800z", 'fill="#e58cff"') +
      '<circle cx="16" cy="16" r="2"/>',
  },
};
