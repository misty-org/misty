import { useEffect, useState } from "react";
import {
  cn,
  composerDockClass,
  FramedBar,
  FramedPage,
  Separator,
  Skeleton,
  SkeletonControl,
  Surface,
} from "@misty/ui";
import { AgentSettingsModal } from "@/features/agents/personal/AgentSettingsModal";
import { AgentSetup } from "@/features/agents/personal/AgentSetup";
import { AgentEditor } from "@/features/agents/personal/AgentEditor";
import { AgentDiscardDialog } from "./AgentDiscardDialog";
import { AgentWorkspaceFrame } from "@/features/agents/methods/AgentWorkspaceFrame";
import { AgentsTaskContent, AgentsTaskHeader } from "./AgentsTaskContent";
import { createAgentsPageActions, deriveAgentsPageView } from "./agents_page_actions";
import { useAgentsPageState } from "./use_agents_page_state";

export default function NativeAgentsPage() {
  return <AgentsWorkspacePage />;
}

function AgentsWorkspacePage() {
  const state = useAgentsPageState();
  const actions = createAgentsPageActions(state);
  const view = deriveAgentsPageView(state);
  const {
    user,
    spaceId,
    loading,
    profile,
    access,
    guard,
    workspacePage,
    settingsModalOpen,
    settingsModalTab,
    settingsModalMode,
    setSettingsModalOpen,
    setParams,
    agentConversations,
    activeConversationId,
    workspaceRef,
    agents,
    load,
  } = state;
  const { setEditorStatus } = guard;
  const { select, closeSettings, saveProfile, removeProfile, openConnections } = actions;
  const [editingId, setEditingId] = useState<string>();
  useEffect(() => {
    if (!settingsModalOpen) setEditingId(undefined);
  }, [settingsModalOpen]);
  const { openSettingsModal } = actions;
  const linkedSettings = state.params.get("agentSettings");
  useEffect(() => {
    if (!linkedSettings || !agents.some((agent) => agent.id === linkedSettings)) return;
    setEditingId(linkedSettings);
    openSettingsModal("settings");
    const next = new URLSearchParams(state.params);
    next.delete("agentSettings");
    setParams(next, { replace: true });
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per link, when its agent is known
  }, [linkedSettings, agents]);
  const editing = agents.find((agent) => agent.id === editingId) ?? profile;
  const elsewhere = Boolean(editing && editing.id !== profile?.id);
  const settleElsewhere = async () => {
    await load(user.id);
    guard.cancel();
    setSettingsModalOpen(false);
  };
  const profileSection = () =>
    editing && (
      <AgentEditor
        key={`${user?.id}:${editing.id}:${spaceId}`}
        profile={editing}
        onStatusChange={setEditorStatus}
        onSaved={elsewhere ? settleElsewhere : saveProfile}
        onRemoved={elsewhere ? settleElsewhere : removeProfile}
      />
    );
  const { showWorkspace } = view;
  const taskContent = <AgentsTaskContent state={state} actions={actions} />;
  const taskHeader = <AgentsTaskHeader state={state} view={view} />;
  return (
    <Surface
      as="main"
      tone="workspace"
      ref={workspaceRef}
      className={
        "@container/agents relative flex h-full min-h-0 min-w-0 overflow-hidden " +
        "text-control leading-normal"
      }
      data-settings-open={settingsModalOpen}
    >
      {showWorkspace && profile ? (
        <AgentWorkspaceFrame
          key={user?.id}
          agent={profile}
          accountId={user.id}
          page={workspacePage}
          conversations={agentConversations}
          conversationId={activeConversationId}
          disabled={view.disabled}
          header={taskHeader}
          onNewTask={() => select(profile.id, true)}
        >
          {taskContent}
        </AgentWorkspaceFrame>
      ) : loading && !profile ? (
        <AgentsPageSkeleton chat={Boolean(activeConversationId)} />
      ) : (
        <FramedPage header={taskHeader}>{taskContent}</FramedPage>
      )}
      <AgentSettingsModal
        open={settingsModalOpen}
        onOpenChange={(open) => (open ? setSettingsModalOpen(true) : closeSettings())}
        activeTab={settingsModalTab}
        mode={settingsModalMode}
      >
        {settingsModalMode === "edit" && profileSection()}
        {settingsModalMode === "create" && (
          <AgentSetup
            key={`${user?.id}:create`}
            access={access}
            onConnections={openConnections}
            onStatusChange={setEditorStatus}
            onSaved={saveProfile}
          />
        )}
      </AgentSettingsModal>
      <AgentDiscardDialog open={guard.pending} onCancel={guard.cancel} onDiscard={guard.discard} />
    </Surface>
  );
}

const replyWidths = ["w-3/4", "w-full", "w-5/6", "w-2/3", "w-full", "w-1/2"];

function AgentsPageSkeleton({ chat }: { chat: boolean }) {
  const composer = <Skeleton className="h-28 w-full rounded-xl" />;
  return (
    <div
      role="status"
      aria-label="Agents"
      aria-busy="true"
      className="flex h-full min-h-0 min-w-0 flex-1 flex-row"
    >
      <span className="sr-only">Agents</span>
      <div className="flex min-h-0 min-w-0 flex-1" aria-hidden="true">
        <FramedPage toolbar={<FramedBar start={<Skeleton className="h-3.5 w-40" />} />}>
          <div className="flex min-h-0 min-w-0 flex-1">
            <div className="flex min-h-0 min-w-0 flex-1 flex-col">
              <div className="flex flex-1 flex-col justify-end px-4 pt-4 pb-6">
                {chat ? (
                  <div className="grid gap-4">
                    {replyWidths.slice(0, 3).map((width, index) => (
                      <div key={index} className="flex gap-4">
                        <Skeleton className="size-10 flex-none rounded-full" />
                        <div className="grid flex-1 content-start gap-2 pt-1">
                          <Skeleton className="h-3.5 w-32" />
                          <Skeleton className={cn("h-3.5", width)} />
                        </div>
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="grid justify-items-start gap-2">
                    <Skeleton className="mb-2 size-16 rounded-full" />
                    <Skeleton className="h-7 w-40" />
                    <Skeleton className="h-3.5 w-72" />
                  </div>
                )}
              </div>
              <div className={composerDockClass}>{composer}</div>
            </div>
            <Separator orientation="vertical" />
            <Surface tone="sidebar" className="flex min-h-0 flex-none">
              <div className="flex flex-none flex-col gap-1 px-3 pt-[calc((var(--ui-header)-var(--spacing)*8)/2)] pb-2">
                {Array.from({ length: 4 }, (_, index) => (
                  <SkeletonControl key={index} kind="icon" />
                ))}
              </div>
            </Surface>
          </div>
        </FramedPage>
      </div>
    </div>
  );
}
