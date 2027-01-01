import {
  defaultThreadFor,
  threadOf,
  type WorkspaceThread,
} from "@misty/core/workspaces/workspaceThreads";
import {
  ActionSheet,
  ConfirmSheet,
  Field,
  GroupRow,
  Icon,
  IconButton,
  NavGroup,
  NavRow,
  Notice,
  RowGroup,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import {
  Archive,
  Ellipsis,
  FolderPlus,
  GitBranch,
  Pencil,
  Plus,
  Trash2,
} from "lucide-react-native";
import { useEffect, useMemo, useState } from "react";
import { View } from "react-native";
import type { Conversation } from "@/state/types";
import { useThreads } from "@/state/threadStore";
import { NameSheet } from "@/app/shell/NameSheet";
import { ConversationRow } from "@/features/build/ConversationRow";
import { BranchChoiceSheet } from "./BranchSheet";

/** A workspace's conversations, under the threads they belong to. */
export function ThreadList({
  workspaceId,
  git,
  conversations,
  onOpen,
  onNew,
}: {
  workspaceId: string;
  /** Its branches can be read. */ git: boolean;
  conversations: readonly Conversation[];
  onOpen: (id: string) => void;
  onNew: (threadId?: string) => void;
}) {
  const { threads: read, problem } = useThreads((state) => state.byWorkspace[workspaceId]) ?? {};
  const { load } = useThreads.getState();
  const [folded, setFolded] = useState<readonly string[]>([]);
  const [held, setHeld] = useState<WorkspaceThread>();
  const [sheet, setSheet] = useState<"menu" | "new" | "rename" | "archive" | "delete">();
  useEffect(() => void load(workspaceId), [load, workspaceId]);
  const threads = useMemo(
    () => (read?.length ? read : [defaultThreadFor(workspaceId)]),
    [read, workspaceId],
  );
  const close = () => setSheet(undefined);
  const named = held?.name ?? "";
  const rowsOf = (list: readonly Conversation[]) =>
    list.map((item) => (
      <ConversationRow key={item.id} conversation={item} onPress={() => onOpen(item.id)} />
    ));
  const inThread = (thread: WorkspaceThread) =>
    conversations.filter((item) => threadOf(threads, item.thread_id)?.id === thread.id);
  const saved = Boolean(read?.length);
  return (
    <View>
      <SectionHeading
        title="Conversations"
        end={
          <View className="flex-row">
            {saved ? (
              <IconButton label="New thread" icon={FolderPlus} onPress={() => setSheet("new")} />
            ) : null}
            <IconButton label="New conversation" icon={Plus} onPress={() => onNew()} />
          </View>
        }
      />
      {problem ? (
        <Notice
          tone="error"
          message={problem}
          action={{ label: "Try again", onPress: () => void load(workspaceId) }}
          className="mx-3 mb-1"
        />
      ) : null}
      {threads.length > 1 ? (
        threads.map((thread) => {
          const own = inThread(thread);
          const open = !folded.includes(thread.id);
          return (
            <NavGroup
              key={thread.id}
              title={[thread.name, thread.gitBranch].filter(Boolean).join(" · ")}
              open={open}
              onToggle={() =>
                setFolded(open ? [...folded, thread.id] : folded.filter((id) => id !== thread.id))
              }
              end={
                <IconButton
                  label={`${thread.name} menu`}
                  icon={Ellipsis}
                  onPress={() => {
                    setHeld(thread);
                    setSheet("menu");
                  }}
                />
              }
            >
              {open ? rowsOf(own) : null}
              {open && !own.length ? (
                <Text size="meta" tone="muted" className="px-4 pb-2">
                  Nothing in this thread yet.
                </Text>
              ) : null}
            </NavGroup>
          );
        })
      ) : (
        <>
          {rowsOf(conversations)}
          {conversations.length ? null : (
            <NavRow
              mark={<Icon icon={Plus} color="cream-muted" />}
              label="Start the first one"
              onPress={() => onNew()}
            />
          )}
        </>
      )}
      <ActionSheet
        open={sheet === "menu"}
        onClose={() => setSheet((now) => (now === "menu" ? undefined : now))}
        label={named}
        rows={[
          { label: "New conversation here", icon: Plus, onPress: () => onNew(held?.id) },
          { label: "Rename thread", icon: Pencil, onPress: () => setSheet("rename") },
          { label: "Archive thread", icon: Archive, onPress: () => setSheet("archive") },
          { label: "Delete thread", icon: Trash2, danger: true, onPress: () => setSheet("delete") },
        ]}
      />
      <NewThreadSheet workspaceId={workspaceId} git={git} open={sheet === "new"} onClose={close} />
      <NameSheet
        open={sheet === "rename"}
        onClose={close}
        title="Rename thread"
        start={named}
        confirm="Rename"
        onConfirm={async (name) => held && useThreads.getState().rename(held, name)}
      />
      <ConfirmSheet
        open={sheet === "archive"}
        onClose={close}
        title={`Archive ${named}?`}
        body="The thread leaves the list on all your devices. Its conversations move to the first thread."
        confirm="Archive"
        onConfirm={async () => held && useThreads.getState().archive(held)}
      />
      <ConfirmSheet
        open={sheet === "delete"}
        onClose={close}
        title={`Delete ${named}?`}
        body="The thread is gone from all your devices. Its conversations stay and move to the first thread."
        confirm="Delete"
        danger
        onConfirm={async () => held && useThreads.getState().remove(held)}
      />
    </View>
  );
}

function NewThreadSheet({
  workspaceId,
  git,
  open,
  onClose,
}: {
  workspaceId: string;
  git: boolean;
  open: boolean;
  onClose: () => void;
}) {
  const [name, setName] = useState("");
  const [branch, setBranch] = useState("");
  const [picking, setPicking] = useState(false);
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setName("");
      setBranch("");
    }
  }
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title="New thread"
      confirm="Create thread"
      disabled={!name.trim()}
      onConfirm={() => useThreads.getState().create(workspaceId, name, branch || undefined)}
    >
      {(submit) => (
        <View className="gap-3">
          <Field
            label="Name"
            value={name}
            onChangeText={setName}
            placeholder="Feature work"
            maxLength={80}
            autoFocus
            returnKeyType="done"
            onSubmitEditing={submit}
          />
          {git ? (
            <RowGroup note="The branch is shown with the thread. It isn’t switched to.">
              <GroupRow
                icon={GitBranch}
                label="Branch"
                value={branch || "None"}
                onPress={() => setPicking(true)}
              />
            </RowGroup>
          ) : null}
          {/* Inside, so it rises over this sheet and not under it. */}
          <BranchChoiceSheet
            workspaceId={workspaceId}
            open={picking}
            onClose={() => setPicking(false)}
            mode="existing"
            value={branch}
            onPick={setBranch}
          />
        </View>
      )}
    </ConfirmSheet>
  );
}
