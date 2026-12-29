/* The icons of the Tools page: lines in the accent colour, with "soft" parts faintly filled. */
const icons = {
  seedmap: (
    <>
      <path className="soft" d="M9 4l6 2.5v13.5L9 17.5z" />
      <path d="M3 6.5 9 4l6 2.5L21 4v13.5L15 20l-6-2.5L3 20zM9 4v13.5M15 6.5V20" />
    </>
  ),
  world: (
    <>
      <circle className="soft" cx="12" cy="12" r="9" />
      <circle cx="12" cy="12" r="9" />
      <path d="M3 12h18M12 3c3 2.5 4.3 5.5 4.3 9s-1.3 6.5-4.3 9c-3-2.5-4.3-5.5-4.3-9S9 5.5 12 3z" />
    </>
  ),
  preview: (
    <>
      <path className="soft" d="M12 3l8 4.5-8 4.5-8-4.5z" />
      <path d="M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9" />
    </>
  ),
  materials: (
    <>
      <path className="soft" d="M8.5 3.5h7v7h-7z" />
      <path d="M8.5 3.5h7v7h-7zM4 13.5h7v7H4zM13 13.5h7v7h-7z" />
    </>
  ),
  circles: (
    <>
      <path className="soft" fillRule="evenodd" d="M9 3h6v3h3v3h3v6h-3v3h-3v3H9v-3H6v-3H3V9h3V6h3zM9 9v6h6V9z" />
      <path d="M9 3h6v3h3v3h3v6h-3v3h-3v3H9v-3H6v-3H3V9h3V6h3zM9 9h6v6H9z" />
    </>
  ),
  mapart: (
    <>
      <path className="soft" d="M4 18l5.5-6 4 4 2.5-2.5 4 4.5z" />
      <path d="M4 4h16v16H4zM4 18l5.5-6 4 4 2.5-2.5 4 4.5" />
      <circle cx="15.5" cy="8.5" r="1.6" />
    </>
  ),
  recipes: (
    <>
      <path className="soft" d="M4 4h5.3v5.3H4zM14.7 9.3H20v5.4h-5.3zM9.3 14.7h5.4V20H9.3z" />
      <path d="M4 4h16v16H4zM4 9.3h16M4 14.7h16M9.3 4v16M14.7 4v16" />
    </>
  ),
  ores: (
    <>
      <path className="soft" d="M7 9h10l-5 11z" />
      <path d="M7 4h10l4 5-9 11L3 9zM3 9h18M7 9l5 11 5-11M7 4v5M17 4v5" />
    </>
  ),
  portals: (
    <>
      <path className="soft" d="M9 7h6v10H9z" />
      <path d="M5 3h14v18H5zM9 7h6v10H9z" />
    </>
  ),
  enchant: (
    <>
      <path className="soft" d="M7 9h14c-.5 2.5-2.5 4-5.5 4.5V16h-5v-2.5C8 13 7 11.5 7 9z" />
      <path d="M7 9h14c-.5 2.5-2.5 4-5.5 4.5V16l2.5 4H8l2.5-4v-2.5C6.5 13 4 11.5 3 9zM6 3v4M4 5h4" />
    </>
  ),
  banner: (
    <>
      <path className="soft" d="M7 5h10v13l-5-3-5 3z" />
      <path d="M4 5h16M7 5h10v13l-5-3-5 3zM12 3v2M12 15v6" />
    </>
  ),
  commands: (
    <>
      <path className="soft" d="M3 5h18v14H3z" />
      <path d="M3 5h18v14H3zM7 9l3 3-3 3M12.5 15H17" />
    </>
  ),
};

export type ToolIconName = keyof typeof icons;

export function ToolIcon({ name }: { name: ToolIconName }) {
  return (
    <span className="tool-icon">
      <svg viewBox="0 0 24 24" aria-hidden="true">
        {icons[name]}
      </svg>
    </span>
  );
}
