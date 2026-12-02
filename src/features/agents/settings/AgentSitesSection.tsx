import { useNotice } from "@misty/ui";
import { useEffect, useState, type ReactNode } from "react";
import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";
import { type AiUserSettings } from "@/features/agents/runs/invocations/ai_settings_types";
import { DesktopSettingsRow } from "@/features/settings";
import { SwitchControl, TextAreaControl } from "@/features/settings/SettingsControls";

export function AgentSitesSection(props: { children?: ReactNode }) {
  const [settings, setSettings] = useState<AiUserSettings | null>(null);
  const [working, setWorking] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    aiSurfaceAPI
      .settings()
      .then((result) => live && setSettings(result.settings))
      .catch(() => live && setError("These settings couldn’t load."));
    return () => {
      live = false;
    };
  }, []);
  const save = async (change: { block_sensitive?: boolean; blocked_sites?: string[] }) => {
    if (working) return;
    setWorking(true);
    setError("");
    try {
      setSettings((await aiSurfaceAPI.updateAgentSites(change)).settings);
    } catch {
      setError("Site access could not be saved. Try again.");
    } finally {
      setWorking(false);
    }
  };
  const sites = settings?.agent_blocked_sites ?? [];
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  return (
    <>
      {props.children}
      <DesktopSettingsRow
        label="Banking, crypto and adult sites"
        description="Agents never act on these sites, and never open them in your own tabs."
      >
        <SwitchControl
          checked={settings?.agent_block_sensitive ?? true}
          disabled={!settings || working}
          onChange={(value) => void save({ block_sensitive: value })}
        />
      </DesktopSettingsRow>
      <DesktopSettingsRow label="Other sites" description="One per line. Covers subdomains.">
        <TextAreaControl
          value={sites.join("\n")}
          placeholder="example.com"
          rows={3}
          disabled={!settings || working}
          onCommit={(value) =>
            void save({
              blocked_sites: value
                .split(/[\n,]/)
                .map((site) => site.trim())
                .filter(Boolean),
            })
          }
        />
      </DesktopSettingsRow>
    </>
  );
}
