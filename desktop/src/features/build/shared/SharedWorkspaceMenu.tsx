import {
  Archive,
  ArchiveRestore,
  ArrowRightLeft,
  Bot,
  HelpCircle,
  ListChecks,
  LogOut,
  Pencil,
  Terminal,
  UserPlus,
  Users,
} from "lucide-react";
import {
  AgentLogo,
  MenuCheckItem,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuSubmenu,
} from "@misty-ui/desktop";
import { engineDisplayName } from "@features/agents/engineCatalog";
import type { Space } from "@features/spaces";
import { hasChat, OFFERED_ENGINES } from "@misty/agent-kit/engines/engineNames";
import { memberOf, type SharedWorkspace } from "@misty/live/spaces/sharedWorkspaces";
import {
  changeSharedWorkspace,
  mayManage,
  setSharedQuestionSharing,
  type SharedAction,
} from "./sharedActions";
import { sharedHere } from "./sharedNative";

/** Everything that can be done to a shared workspace, on its row in the sidebar and in its own bar. */
export function SharedWorkspaceMenu({
  workspace,
  space,
  userId,
  onAct,
}: {
  workspace: SharedWorkspace;
  space: Space | null | undefined;
  userId: string;
  onAct(action: SharedAction): void;
}) {
  const me = memberOf(workspace, userId);
  const manage = mayManage(workspace, userId, space);
  const archived = Boolean(workspace.archived_at);
  const mayJoin = !archived && sharedHere.available();
  const archive = (put: boolean) =>
    void changeSharedWorkspace(
      workspace,
      { archived: put },
      {
        message: put ? `“${workspace.name}” is archived` : `“${workspace.name}” is back`,
        change: { archived: !put },
      },
    );
  const pickAgent = (engine: string) =>
    engine !== workspace.engine_id &&
    void changeSharedWorkspace(
      workspace,
      { engine_id: engine },
      {
        message: `“${workspace.name}” now uses ${engineDisplayName(engine)}`,
        change: { engine_id: workspace.engine_id },
      },
    );
  return (
    <>
      {!mayJoin ? null : me ? (
        <MenuItem icon={ListChecks} label="Joining steps" onSelect={() => onAct("join")} />
      ) : (
        <MenuItem icon={UserPlus} label="Join" onSelect={() => onAct("join")} />
      )}
      {!archived ? <MenuItem icon={Users} label="Access" onSelect={() => onAct("access")} /> : null}
      {me && !archived ? (
        <MenuCheckItem
          icon={HelpCircle}
          label="Let teammates answer plain questions"
          checked={Boolean(me.allow_teammate_answers)}
          onCheckedChange={(checked) => void setSharedQuestionSharing(workspace, checked, true)}
        />
      ) : null}
      {manage && !archived ? (
        <>
          <MenuItem
            icon={ArrowRightLeft}
            label="Transfer ownership"
            onSelect={() => onAct("transfer")}
          />
          <MenuItem icon={Pencil} label="Rename" onSelect={() => onAct("rename")} />
          <MenuItem icon={Terminal} label="Setup steps" onSelect={() => onAct("setup")} />
          <MenuSubmenu icon={Bot} label="Agent">
            <MenuRadioGroup value={workspace.engine_id} onValueChange={pickAgent}>
              {OFFERED_ENGINES.filter(hasChat).map((engine) => (
                <MenuRadioItem
                  key={engine}
                  value={engine}
                  icon={<AgentLogo agent={engine} />}
                  label={engineDisplayName(engine)}
                />
              ))}
            </MenuRadioGroup>
          </MenuSubmenu>
        </>
      ) : null}
      {(mayJoin || (manage && !archived)) && (manage || me) ? <MenuSeparator /> : null}
      {manage ? (
        archived ? (
          <MenuItem icon={ArchiveRestore} label="Restore" onSelect={() => archive(false)} />
        ) : (
          <MenuItem icon={Archive} label="Archive" onSelect={() => archive(true)} />
        )
      ) : null}
      {me ? <MenuItem icon={LogOut} label="Leave" danger onSelect={() => onAct("leave")} /> : null}
    </>
  );
}
