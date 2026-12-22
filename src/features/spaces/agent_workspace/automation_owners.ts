import { useEffect, useState } from "react";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

/** The workspace Automations is open in, with every workspace this window knows. */
export interface AutomationWorkspace {
  id: string;
  name: string;
  /** Workspaces that can show their own automations. An archived one can't. */
  open: readonly string[];
  /** The project it is linked to, whose agent channels are offered first. */
  projectId?: string;
}

interface Owner {
  workspace: string;
  name: string;
}
type Owners = Record<string, Owner>;

const kept = 1000;

// Workspaces exist only on this computer and their ids are never sent anywhere, so which one an
// automation belongs to is kept here too. The server still runs it as before.
const saved = createDeviceSettingMap<Owners>({
  scope: "automations.workspaces.v1",
  normalize(raw) {
    if (!raw || typeof raw !== "object" || Array.isArray(raw)) return;
    return Object.fromEntries(
      Object.entries(raw).flatMap(([id, value]) => {
        const owner = value as Partial<Owner> | null;
        return owner && typeof owner.workspace === "string" && typeof owner.name === "string"
          ? [[id, { workspace: owner.workspace, name: owner.name.slice(0, 80) }]]
          : [];
      }),
    );
  },
});

export interface StrayAutomation {
  id: string;
  name: string;
  /** The workspace it was in, when that one isn't open here. */
  from?: string;
}

export function useAutomationOwners(
  accountId: string,
  spaceId: string,
  workspace: AutomationWorkspace | undefined,
) {
  const key = JSON.stringify([accountId, spaceId]);
  const owners = saved.useEntry(key);
  const [ready, setReady] = useState(false);
  useEffect(() => {
    let current = true;
    void saved.ready().then(() => current && setReady(true));
    return () => {
      current = false;
    };
  }, []);
  const ownerOf = (id: string) => (owners && Object.hasOwn(owners, id) ? owners[id] : undefined);
  return {
    /** Outside a workspace, every automation is listed. */
    here: (id: string) => !workspace || (ready && ownerOf(id)?.workspace === workspace.id),
    /** Automations no open workspace shows. They may still be running. */
    strays: (items: readonly { id: string; name: string }[]): StrayAutomation[] =>
      workspace && ready
        ? items.flatMap(({ id, name }) => {
            const owner = ownerOf(id);
            if (owner && workspace.open.includes(owner.workspace)) return [];
            return [{ id, name, from: owner?.name }];
          })
        : [],
    claim: (id: string) => {
      if (!workspace) return;
      saved.set(key, (before = {}) => {
        const rest = Object.entries(before).filter(([other]) => other !== id);
        rest.push([id, { workspace: workspace.id, name: workspace.name }]);
        return Object.fromEntries(rest.slice(-kept));
      });
    },
    forget: (id: string) => {
      if (!ownerOf(id)) return;
      saved.set(key, (before = {}) =>
        Object.fromEntries(Object.entries(before).filter(([other]) => other !== id)),
      );
    },
  };
}
