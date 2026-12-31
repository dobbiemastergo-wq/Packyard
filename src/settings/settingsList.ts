import type { SettingsTab } from "./SettingsPage";

/** What the settings of a pack are sorted by. */
export const packGroups = {
  general: "General",
  minecraft: "Minecraft",
  files: "Files",
};
export type PackGroup = keyof typeof packGroups;

interface Listed {
  /** The title above the setting itself, which is how the quick search gets to it. */
  title: string;
  /** Other words that find it. */
  also: string;
}

export const packSettings: (Listed & { group: PackGroup })[] = [
  { title: "Name", also: "rename pack", group: "general" },
  { title: "Picture", also: "cover image icon landscape", group: "general" },
  { title: "Desktop shortcut", also: "icon", group: "general" },
  { title: "Delete pack", also: "remove", group: "general" },
  { title: "RAM", also: "memory gb", group: "minecraft" },
  { title: "Window size", also: "resolution screen width height", group: "minecraft" },
  { title: "Java", also: "version runtime", group: "minecraft" },
  { title: "Extra Java options", also: "arguments args jvm flags", group: "minecraft" },
  { title: "Options and keybinds", also: "keys controls copy", group: "files" },
  { title: "Same in every pack", also: "sync share keys keybinds options mods exclude", group: "files" },
  { title: "Check and repair", also: "fix damaged missing broken files", group: "files" },
];

/** Without the graphics card, which only some PCs have a setting for. */
export const appSettings: (Listed & { tab: SettingsTab })[] = [
  { title: "RAM", also: "memory gb", tab: "minecraft" },
  { title: "Window size", also: "resolution screen width height", tab: "minecraft" },
  { title: "Minecraft Launcher", also: "official play start account", tab: "minecraft" },
  { title: "Extra Java options", also: "arguments args jvm flags", tab: "minecraft" },
  { title: "Same in every pack", also: "sync share keys keybinds options mod settings", tab: "minecraft" },
  { title: "Options for new packs", also: "keys keybinds controls", tab: "minecraft" },
  { title: "Theme", also: "look light dark mode", tab: "look" },
  { title: "Text size", also: "font bigger larger zoom read", tab: "look" },
  { title: "Colour", also: "look color accent", tab: "look" },
  { title: "Notifications", also: "tell download done finished taskbar", tab: "general" },
  { title: "Backups", also: "world automatic save before after playing how many keep", tab: "general" },
  { title: "Crashes", also: "explain", tab: "general" },
  { title: "Pack files", also: "mrpack open double-click", tab: "general" },
  { title: "Install buttons on Modrinth", also: "links", tab: "general" },
  { title: "Where your packs are", also: "folder drive disk move location", tab: "general" },
];

export const groupOf = (title: string) =>
  packSettings.find((setting) => setting.title === title)?.group ?? "general";
