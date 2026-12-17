import { Check, Globe } from "lucide-react";
import { MenuItem, notify } from "@misty/ui";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { useProfileWindowStore } from "@/features/app-windows";
import {
  browserProfileScope,
  isValidDataStoreIdentifier,
  useBrowserProfiles,
} from "@/features/browser";
import { switchNamedProfile } from "@/features/agents/tabs/agent_tabs";
import type { AgentBrowserTab, AgentBrowserView, NamedTabProfile } from "./agent_browser_store";
import { canSelectProfile } from "./PrivateBrowserProfiles";

export function NamedBrowserProfileMenu({
  view,
  page,
}: {
  view: AgentBrowserView | undefined;
  page: AgentBrowserTab | undefined;
}) {
  const account = useAgentAccountId();
  const profileId = useProfileWindowStore().profile.id;
  const scopeKey = account && profileId ? browserProfileScope(account, profileId) : undefined;
  const profiles = useBrowserProfiles(scopeKey).filter((item) =>
    isValidDataStoreIdentifier(item.dataStoreIdentifier),
  );

  if (!page || profiles.length === 0 || !canSelectProfile(view, page)) return null;

  const select = async (next: NamedTabProfile | undefined) => {
    try {
      await switchNamedProfile(page.scopeId, next, () => canSelectProfile(view, page));
    } catch {
      notify({ tone: "error", message: "Could not switch browser profile." });
    }
  };

  const isDefault = !page.namedProfile && !page.privateProfile;

  return (
    <>
      <MenuItem
        icon={isDefault ? Check : Globe}
        label="Default profile"
        onSelect={() => void select(undefined)}
      />
      {profiles.map((item) => {
        const active = page.namedProfile?.id === item.id;
        return (
          <MenuItem
            key={item.id}
            icon={active ? Check : Globe}
            label={`Profile: ${item.name}`}
            onSelect={() =>
              void select({
                id: item.id,
                name: item.name,
                storeId: item.dataStoreIdentifier,
              })
            }
          />
        );
      })}
    </>
  );
}
