import { canShareBuildChat } from "@misty/work/spaces/sharedBuildChats";
import {
  ActionSheet,
  BottomSheet,
  Button,
  ConfirmSheet,
  Field,
  FormBody,
  Notice,
  afterSheet,
} from "@misty-ui/mobile";
import { Archive, Pencil, Search, Trash2, Users } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useStore } from "@/model/store";
import type { Conversation } from "@/model/types";
import { ShareBuildChatSheet } from "./ShareBuildChatSheet";

export type ConversationStep = "menu" | "share" | "rename" | "archive" | "delete";

/** What can be done with a conversation, here and on the owner's other devices. */
export function ConversationMenu({
  conversation,
  step,
  onStep,
  onFind,
  onGone,
}: {
  conversation: Conversation;
  step?: ConversationStep;
  onStep: (step?: ConversationStep) => void;
  onFind?: () => void;
  /** It was archived or deleted. */
  onGone?: () => void;
}) {
  const { archive, remove } = useStore.getState();
  const close = () => onStep(undefined);
  const next = (to: ConversationStep) => () => afterSheet(() => onStep(to));
  const name = conversation.title || "this conversation";
  const shareable = canShareBuildChat({
    id: conversation.id,
    workspaceId: conversation.workspace_id,
    startedBy: conversation.started_by,
    archived: Boolean(conversation.archived_at),
  });
  return (
    <>
      <ActionSheet
        open={step === "menu"}
        onClose={close}
        label="Conversation actions"
        rows={[
          ...(onFind
            ? [{ label: "Find in conversation", icon: Search, onPress: () => afterSheet(onFind) }]
            : []),
          ...(shareable ? [{ label: "Share chat", icon: Users, onPress: next("share") }] : []),
          { label: "Rename", icon: Pencil, onPress: next("rename") },
          { label: "Archive", icon: Archive, onPress: next("archive") },
          { label: "Delete", icon: Trash2, danger: true, onPress: next("delete") },
        ]}
      />
      {shareable ? (
        <ShareBuildChatSheet open={step === "share"} conversation={conversation} onClose={close} />
      ) : null}
      <Rename
        key={`${conversation.id}-${step === "rename"}`}
        open={step === "rename"}
        conversation={conversation}
        onClose={close}
      />
      <ConfirmSheet
        open={step === "archive"}
        onClose={close}
        title={`Archive “${name}”?`}
        body="It leaves the list on all of your devices. You can bring it back from Archived conversations."
        confirm="Archive"
        onConfirm={async () => {
          await archive(conversation.id);
          onGone?.();
        }}
      />
      <ConfirmSheet
        danger
        open={step === "delete"}
        onClose={close}
        title={`Delete “${name}”?`}
        body="It is deleted on all of your devices, with everything said in it. The files it changed stay as they are."
        confirm="Delete"
        onConfirm={async () => {
          await remove(conversation.id);
          onGone?.();
        }}
      />
    </>
  );
}

function Rename({
  open,
  conversation,
  onClose,
}: {
  open: boolean;
  conversation: Conversation;
  onClose: () => void;
}) {
  const [name, setName] = useState(conversation.title);
  const { doing, problem, run } = useDoing();
  const ready = Boolean(name.trim()) && name.trim() !== conversation.title;
  const save = () => {
    if (ready)
      void run("save", () => useStore.getState().rename(conversation.id, name.trim())).then(
        (worked) => worked && onClose(),
      );
  };
  return (
    <BottomSheet open={open} onClose={onClose} title="Rename conversation">
      <FormBody>
        <Field
          autoFocus
          label="Name"
          value={name}
          maxLength={200}
          returnKeyType="done"
          onChangeText={setName}
          onSubmitEditing={save}
        />
        {problem ? <Notice tone="error" message={problem} /> : null}
        <View>
          <Button
            size="lg"
            variant="primary"
            label="Save"
            busy={Boolean(doing)}
            disabled={!ready}
            onPress={save}
          />
        </View>
      </FormBody>
    </BottomSheet>
  );
}
