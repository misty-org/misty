import { useState } from "react";
import { Pencil, Plus, Trash2 } from "lucide-react";
import {
  BottomSheet,
  BottomSheetBody,
  BottomSheetFooter,
  BottomSheetHeader,
  BottomSheetTitle,
  Button,
  ChoiceList,
  EmptyState,
  MenuItem,
  RenameItemDialog,
  ThreadRow,
  notify,
  useConfirmDelete,
} from "@misty/ui";
import type { computerDevicesOf } from "@/features/account";
type RemoteDevice = ReturnType<typeof computerDevicesOf>[number];
import { AgentAvatar, NewThreadDialog, type NewThreadChoice } from "@/features/agents";
import type { AgentProfile } from "@/shared/schemas";
import {
  createMobileThread,
  deleteMobileThread,
  mobileThreadTitle,
  renameMobileThread,
  type MobileThreadRow,
} from "./mobile_agent_threads";

export function RemoteHostSheet({
  open,
  onOpenChange,
  computers,
  activeHost,
  onSelect,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  computers: RemoteDevice[];
  activeHost?: RemoteDevice;
  onSelect: (id: string) => void;
}) {
  return (
    <BottomSheet open={open} onOpenChange={onOpenChange} detents={["content"]}>
      <BottomSheetHeader>
        <BottomSheetTitle>Remote execution host</BottomSheetTitle>
      </BottomSheetHeader>
      <BottomSheetBody>
        {computers.length === 0 ? (
          <EmptyState
            title="No computer signed in"
            line="Sign in to Misty on your Mac or Windows computer to run this agent from your phone."
          />
        ) : (
          <ChoiceList
            label="Pick remote computer"
            selected={activeHost ? [activeHost.id] : []}
            onSelect={(id) => {
              onSelect(id);
              onOpenChange(false);
              const picked = computers.find((c) => c.id === id);
              if (picked) notify({ message: `Using ${picked.name || "Computer"}` });
            }}
            options={computers.map((c) => ({
              value: c.id,
              label: `${c.name || "Computer"} (${
                !c.remote_control ? "Remote control off" : c.online ? "Online" : "Asleep"
              }${c.is_main ? ", main" : ""})`,
            }))}
          />
        )}
      </BottomSheetBody>
      {computers.length === 0 ? (
        <BottomSheetFooter>
          <Button variant="secondary" onClick={() => onOpenChange(false)}>
            Done
          </Button>
        </BottomSheetFooter>
      ) : null}
    </BottomSheet>
  );
}

export function ThreadSwitcherSheet({
  open,
  onOpenChange,
  spaceId,
  channelId,
  agent,
  threads,
  activeThreadId,
  me,
  canManage,
  canCreate,
  onSelectThread,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  spaceId: string;
  channelId: string;
  agent: AgentProfile;
  threads: MobileThreadRow[];
  activeThreadId: string;
  me: string;
  canManage: boolean;
  canCreate: boolean;
  onSelectThread: (threadId: string) => void;
}) {
  const [creating, setCreating] = useState(false);
  const [renaming, setRenaming] = useState<MobileThreadRow | null>(null);
  const { confirm, dialog } = useConfirmDelete();

  const handleCreate = async (choice: NewThreadChoice) => {
    const created = await createMobileThread(spaceId, channelId, choice);
    onSelectThread(created.id);
    onOpenChange(false);
  };

  return (
    <>
      <BottomSheet open={open} onOpenChange={onOpenChange} detents={[0.6, 0.92]}>
        <BottomSheetHeader>
          <BottomSheetTitle>Threads</BottomSheetTitle>
        </BottomSheetHeader>
        <BottomSheetBody>
          {threads.length === 0 ? (
            <EmptyState title="No threads yet" />
          ) : (
            <div className="flex flex-col gap-1">
              {threads.map((thread) => {
                const title = mobileThreadTitle(thread);
                const canEdit = !thread.main && (thread.maker_user_id === me || canManage);
                const unread = thread.last_seq > thread.read_seq;
                const working = Boolean(thread.lease_user_id);
                return (
                  <ThreadRow
                    key={thread.id}
                    face={<AgentAvatar agent={agent} face size="xs" />}
                    title={title}
                    unread={unread}
                    selected={thread.id === activeThreadId}
                    state={working ? "working" : undefined}
                    stateLabel={working ? "Working" : undefined}
                    at={working ? undefined : thread.updated_at}
                    onOpen={() => {
                      onSelectThread(thread.id);
                      onOpenChange(false);
                    }}
                    menu={
                      canEdit ? (
                        <>
                          <MenuItem
                            icon={Pencil}
                            label="Rename thread"
                            onSelect={() => setRenaming(thread)}
                          />
                          <MenuItem
                            icon={Trash2}
                            label="Delete thread"
                            danger
                            onSelect={() =>
                              void confirm({
                                title: `Delete "${title}"?`,
                                what: "Its messages are deleted for everyone in the channel. This can't be undone.",
                                onConfirm: async () => {
                                  await deleteMobileThread(spaceId, channelId, thread.id);
                                  if (thread.id === activeThreadId) {
                                    const main = threads.find((item) => item.main);
                                    if (main) onSelectThread(main.id);
                                  }
                                },
                              })
                            }
                          />
                        </>
                      ) : undefined
                    }
                  />
                );
              })}
            </div>
          )}
        </BottomSheetBody>
        {canCreate ? (
          <BottomSheetFooter>
            <Button variant="primary" icon={Plus} onClick={() => setCreating(true)}>
              New thread
            </Button>
          </BottomSheetFooter>
        ) : null}
      </BottomSheet>

      {creating ? (
        <NewThreadDialog onCreate={handleCreate} onClose={() => setCreating(false)} />
      ) : null}

      {renaming ? (
        <RenameItemDialog
          key={renaming.id}
          title="Rename thread"
          initialName={mobileThreadTitle(renaming)}
          onConfirm={(name) => renameMobileThread(spaceId, channelId, renaming.id, name)}
          onClose={() => setRenaming(null)}
        />
      ) : null}

      {dialog}
    </>
  );
}
