import {
  duplicateIssue,
  itemEdits,
  validateGitLabEdits,
  validateItemText,
  type GitHubCloseReason,
  type GitHubItemDetails,
  type GitHubItemOperation,
} from "@misty-ui/shared/review";
import { askApp } from "@misty/agent-kit/host/appRequests";
import { ChoiceGroup, ConfirmSheet, Field, Notice, Text } from "@misty-ui/mobile";
import { useCallback, useEffect, useState } from "react";
import { askWorkspace, workspaceGone } from "@/state/asked";
import { reasonOf } from "@/state/reason";
import { useWorkspace } from "./AskedPage";
import { isOpen, providerOf, targetOf, type ForgeItem } from "./forgeItem";

type Props = { open: boolean; item: ForgeItem; workspaceId: string; onClose: () => void };

/** An item as its provider has it now, read each time the sheet opens. A change is refused when it moved on since. */
function useDetails(open: boolean, item: ForgeItem, workspaceId: string) {
  const { computer } = useWorkspace(workspaceId);
  const [details, setDetails] = useState<GitHubItemDetails>();
  const [problem, setProblem] = useState<string>();
  const { number, url, headSha } = targetOf(item);
  const computerId = computer?.id;
  const read = useCallback(
    (duplicate?: number) => {
      if (!computerId) return Promise.reject(new Error(`${workspaceGone}.`));
      return askApp(computerId, "items.details", {
        workspace: workspaceId,
        number,
        url,
        headSha,
        duplicate,
      });
    },
    [computerId, headSha, number, url, workspaceId],
  );
  const load = useCallback(() => {
    setProblem(undefined);
    return read().then(setDetails, (reason) => setProblem(reasonOf(reason)));
  }, [read]);
  useEffect(() => {
    if (!open) return;
    setDetails(undefined);
    void load();
  }, [load, open]);
  const update = async (operation: GitHubItemOperation) => {
    if (!details) return;
    try {
      await askWorkspace(workspaceId, "items.update", {
        number,
        url,
        headSha,
        update: { viewer: details.viewer, revision: details.revision, operation },
      });
    } catch (reason) {
      // What was typed stays, and the next try starts from what is there now.
      await load();
      throw reason;
    }
  };
  return { details, problem, load, read, update };
}

/** Changes an item's title and description. */
export function EditItemSheet({ open, item, workspaceId, onClose }: Props) {
  const { details, problem, load, update } = useDetails(open, item, workspaceId);
  const [typed, setTyped] = useState<{ title?: string; body?: string }>({});
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setTyped({});
  }
  const title = typed.title ?? details?.title ?? "";
  const body = typed.body ?? details?.body ?? "";
  const edit = details && itemEdits(details, title, body);
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title={
        item.kind === "issue"
          ? "Edit issue"
          : providerOf(item) === "GitLab"
            ? "Edit merge request"
            : "Edit pull request"
      }
      confirm="Save"
      disabled={!edit || (edit.title === undefined && edit.body === undefined)}
      onConfirm={async () => {
        if (!details || !edit) return;
        const wrong =
          validateItemText(edit) ??
          (providerOf(item) === "GitLab"
            ? validateGitLabEdits(edit, details.title, item.kind === "pull")
            : undefined);
        if (wrong) throw new Error(wrong);
        await update(edit);
      }}
    >
      {problem ? (
        <Notice
          tone="error"
          message={problem}
          action={{ label: "Try again", onPress: () => void load() }}
        />
      ) : null}
      <Field
        label="Title"
        editable={Boolean(details)}
        value={title}
        onChangeText={(next) => setTyped({ ...typed, title: next })}
      />
      <Field
        label="Description"
        multiline
        editable={Boolean(details)}
        value={body}
        onChangeText={(next) => setTyped({ ...typed, body: next })}
        className="max-h-64 min-h-32"
      />
      {details ? (
        <Text size="meta" tone="muted" className="px-1">
          Saved as @{details.viewer.name}.
        </Text>
      ) : null}
    </ConfirmSheet>
  );
}

/** Closes an issue with a reason, or opens it again. */
export function IssueStateSheet({
  open,
  item,
  workspaceId,
  onClose,
  onMoved,
}: Props & { onMoved: (to: "open" | "closed") => void }) {
  const provider = providerOf(item);
  const { details, problem, load, read, update } = useDetails(
    open && Boolean(provider),
    item,
    workspaceId,
  );
  // It keeps what it was opened for while it leaves.
  const [closing, setClosing] = useState(true);
  const [wasOpen, setWasOpen] = useState(open);
  const [reason, setReason] = useState<GitHubCloseReason>("completed");
  const [original, setOriginal] = useState("");
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setClosing(isOpen(item));
      setReason("completed");
      setOriginal("");
    }
  }
  const work = async () => {
    if (!provider)
      await askWorkspace(workspaceId, "issues.state", {
        number: item.number,
        state: closing ? "closed" : "open",
      });
    else if (!closing) await update({ action: "reopen" });
    else if (provider === "GitLab") await update({ action: "closeIssue" });
    else if (reason !== "duplicate") await update({ action: "close", reason });
    else {
      const { number, error } = duplicateIssue(original, item.number);
      if (number === undefined) throw new Error(error);
      const { revision } = await read(number);
      await update({ action: "duplicate", number, revision });
    }
    onMoved(closing ? "closed" : "open");
  };
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title={closing ? `Close #${item.number}?` : `Reopen #${item.number}?`}
      body={details ? `${details.title}\n\nThis is done as @${details.viewer.name}.` : undefined}
      confirm={closing ? "Close" : "Reopen"}
      danger={closing}
      disabled={Boolean(provider) && !details}
      onConfirm={work}
    >
      {problem ? (
        <Notice
          tone="error"
          message={problem}
          action={{ label: "Try again", onPress: () => void load() }}
        />
      ) : null}
      {closing && provider === "GitHub" ? (
        <ChoiceGroup<GitHubCloseReason>
          label="Why it is closed"
          value={reason}
          onChange={setReason}
          options={[
            { value: "completed", label: "Completed" },
            { value: "not_planned", label: "Not planned" },
            { value: "duplicate", label: "Duplicate" },
          ]}
        />
      ) : null}
      {closing && reason === "duplicate" ? (
        <Field
          autoFocus
          label="The issue it repeats"
          placeholder="#123"
          value={original}
          onChangeText={setOriginal}
          keyboardType="numbers-and-punctuation"
        />
      ) : null}
    </ConfirmSheet>
  );
}
