import { useCallback, useState, type ReactNode } from "react";
import { Building2 } from "lucide-react";
import { EmptyState, Office, type OfficeAgent } from "@misty/ui";
import type { TerminalAgentId } from "@/features/agents";
import { requestOpenRoute } from "@/shared/lib/open_route";
import {
  buildThreadPath,
  createBuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { NewThreadModelPopover } from "@/desktop/shell/DesktopLayout/build-page/NewThreadModelPopover";
import { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import { globalPagePath } from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { OfficeCard } from "./OfficeCard";
import { useOfficeMessages } from "./office_mail";
import { useOffice } from "./use_office";

function NewAgent({
  scope,
  roomId,
  children,
}: {
  scope: string;
  roomId: string;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const folderId = roomId.slice(roomId.indexOf("/") + 1);
  const repo = useRepositoryRegistry(scope).find((item) => item.id === folderId);
  if (!repo) return null;
  return (
    <NewThreadModelPopover
      scope={scope}
      open={open}
      onOpenChange={setOpen}
      folderPath={repo.path}
      side="bottom"
      onSelect={(engine: TerminalAgentId) => {
        const made = createBuildThread(scope, {
          folderId: repo.id,
          folderPath: repo.path,
          worktreeMode: "local",
          engine,
        });
        requestOpenRoute(buildThreadPath(made.id));
      }}
    >
      {children}
    </NewThreadModelPopover>
  );
}

/** The Office: every agent of this person at work, on all of their computers, in one place. */
export function OfficePage({ account, scope }: { account: string; scope: string }) {
  const office = useOffice(account, scope);
  const messages = useOfficeMessages(office);
  const { workers } = office;
  const renderCard = useCallback(
    (agent: OfficeAgent, close: () => void) => {
      const worker = workers.get(agent.id);
      return worker ? <OfficeCard worker={{ ...worker, agent }} close={close} /> : null;
    },
    [workers],
  );
  const renderNew = useCallback(
    (roomId: string, desk: ReactNode) => (
      <NewAgent scope={scope} roomId={roomId}>
        {desk}
      </NewAgent>
    ),
    [scope],
  );
  if (!office.anyone && !office.hasProject)
    return (
      <EmptyState
        icon={Building2}
        title="Nobody works here yet"
        line="Your agents and Bots appear here once you start one."
        explain
        action={{
          label: "Open Build",
          onClick: () => requestOpenRoute(globalPagePath("workbench")),
        }}
      />
    );
  return (
    <Office
      buildings={office.buildings}
      lounge={office.lounge}
      messages={messages}
      renderCard={renderCard}
      renderNew={renderNew}
    />
  );
}
