import { GeneralSettings } from "./GeneralSettings";
import { LookSettings } from "./LookSettings";
import { MinecraftSettings } from "./MinecraftSettings";
import "./settings.css";

/** A new kind of setting gets a tab here, and its own component below. */
const tabs = {
  minecraft: "Minecraft",
  look: "Look",
  general: "General",
};
export type SettingsTab = keyof typeof tabs;

export function SettingsPage(props: {
  tab: SettingsTab;
  onTab: (tab: SettingsTab) => void;
  onStorage: () => void;
  onMoved: (text: string) => Promise<void>;
  onError: (error: unknown) => void;
}) {
  const { tab, onError } = props;
  return (
    <>
      <div className="settings-heading">
        <h1>Settings</h1>
      </div>
      <div className="settings-page">
        <nav className="tabs" aria-label="Settings">
          {(Object.keys(tabs) as SettingsTab[]).map((id) => (
            <button key={id} aria-pressed={tab === id} onClick={() => props.onTab(id)}>
              {tabs[id]}
            </button>
          ))}
        </nav>
        {/* A new one for each tab, so that its box and what is in it move as one. */}
        <div key={tab}>
          {tab === "minecraft" && <p>For all packs. A pack's own settings go first.</p>}
          <div className="settings">
            {tab === "minecraft" && <MinecraftSettings onError={onError} />}
            {tab === "look" && <LookSettings />}
            {tab === "general" && (
              <GeneralSettings
                onStorage={props.onStorage}
                onMoved={props.onMoved}
                onError={onError}
              />
            )}
          </div>
        </div>
      </div>
    </>
  );
}
