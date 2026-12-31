import { useNotice } from "@misty-ui/desktop";
import { useEffect, useState, type ReactNode } from "react";
import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";
import { type AiUserSettings } from "@/features/agents/runs/invocations/aiSettingsTypes";
import { DesktopSettingsRow } from "@/features/settings";
import { TextAreaControl } from "@/features/settings/SettingsControls";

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
  const save = async (change: { blocked_sites: string[] }) => {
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
