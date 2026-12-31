import { useEffect, useState } from "react";
import { Pencil, RefreshCw } from "lucide-react";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  Badge,
  Button,
  CodeBlock,
  Field,
  Input,
  PaneLoading,
  Text,
  Textarea,
} from "@misty-ui/desktop";
import { errorText } from "@/shared/lib/format";
import type { UnifiedExtensionItem } from "./extensionItems";
import { SkillHistorySection } from "./SkillHistorySection";
import { splitSkillMarkdown, type SkillContentView } from "./skillManagement";
import { recordSkillVersion } from "./skillStore";

/** A skill's own text: read, edited, updated from its source and put back to an earlier version. */
export function SkillInstructions({
  item,
  busy,
  readOnly,
  onReadContent,
}: {
  item: UnifiedExtensionItem;
  busy?: boolean;
  readOnly?: boolean;
  onReadContent?: (extensionId: string) => Promise<SkillContentView>;
}) {
  const [contentView, setContentView] = useState<SkillContentView | null>(null);
  const [loadingContent, setLoadingContent] = useState(false);
  const [editing, setEditing] = useState(false);
  const [draftName, setDraftName] = useState("");
  const [draftDescription, setDraftDescription] = useState("");
  const [draftInstructions, setDraftInstructions] = useState("");
  const [savingEdit, setSavingEdit] = useState(false);
  const [editError, setEditError] = useState<string | null>(null);
  const [updatingSource, setUpdatingSource] = useState(false);
  const [confirmOverwrite, setConfirmOverwrite] = useState<string | null>(null);
  const [historyTick, setHistoryTick] = useState(0);

  useEffect(() => {
    setContentView(null);
    setEditing(false);
    setEditError(null);
    setConfirmOverwrite(null);

    if (!onReadContent) {
      setLoadingContent(false);
      return;
    }
    let active = true;
    setLoadingContent(true);
    void onReadContent(item.id)
      .then((loaded) => {
        if (active) setContentView(loaded);
      })
      .catch(() => {
        // Non-native or remote-device views fall back to item.skillContent.
      })
      .finally(() => {
        if (active) setLoadingContent(false);
      });
    return () => {
      active = false;
    };
  }, [item.id, onReadContent]);

  const displayedContent = contentView?.content ?? item.skillContent ?? "";
  const canEditSkill =
    !readOnly && Boolean(item.onSaveEdit) && Boolean(item.editable || contentView?.editable);
  const canUpdateFromSource =
    !readOnly && Boolean(item.updatableFromSource && item.onUpdateFromSource);
  const locallyEdited = Boolean(contentView?.locallyEdited ?? item.locallyEdited);

  const startEditing = () => {
    const parsed = splitSkillMarkdown(
      displayedContent,
      item.skillSlug || item.name,
      item.description ?? "",
    );
    setDraftName(parsed.name || item.name);
    setDraftDescription(parsed.description);
    setDraftInstructions(parsed.instructions);
    setEditError(null);
    setEditing(true);
  };

  const handleSaveEdit = async () => {
    if (!item.onSaveEdit) return;
    setSavingEdit(true);
    setEditError(null);
    try {
      if (displayedContent) {
        recordSkillVersion(item.id, displayedContent, "Before edit");
      }
      await item.onSaveEdit({
        name: draftName.trim(),
        description: draftDescription.trim(),
        instructions: draftInstructions.trim(),
      });
      const updatedMarkdown = `---\nname: ${draftName.trim()}\ndescription: ${draftDescription.trim()}\n---\n\n${draftInstructions.trim()}\n`;
      recordSkillVersion(item.id, updatedMarkdown, "Edited in Skill Store");
      setHistoryTick((t) => t + 1);
      setEditing(false);
      if (onReadContent) {
        void onReadContent(item.id)
          .then(setContentView)
          .catch(() => undefined);
      }
    } catch (cause) {
      setEditError(errorText(cause));
    } finally {
      setSavingEdit(false);
    }
  };

  const handleUpdateFromSource = async (force: boolean) => {
    if (!item.onUpdateFromSource) return;
    setUpdatingSource(true);
    try {
      const result = await item.onUpdateFromSource(force);
      if (result?.status === "confirm_overwrite") {
        setConfirmOverwrite(
          result.message ||
            "You edited this skill locally. Updating from its source will replace your edits.",
        );
        return;
      }
      setConfirmOverwrite(null);
      if (result?.skill?.content) {
        setContentView((prev) =>
          prev
            ? { ...prev, content: result.skill!.content, locallyEdited: false }
            : {
                content: result.skill!.content,
                editable: true,
                sourceKind: result.skill!.sourceKind,
                sourceRef: result.skill!.sourceRef,
                locallyEdited: false,
                filePath: result.skill!.filePath,
              },
        );
      } else if (onReadContent) {
        void onReadContent(item.id)
          .then(setContentView)
          .catch(() => undefined);
      }
    } finally {
      setUpdatingSource(false);
    }
  };

  return (
    <>
      <div className="flex flex-col gap-2">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Text size="meta" tone="muted">
              Instructions
            </Text>
            {locallyEdited ? <Badge tone="amber">Edited locally</Badge> : null}
          </div>
          {!editing ? (
            <div className="flex items-center gap-1.5">
              {canUpdateFromSource ? (
                <Button
                  size="sm"
                  variant="secondary"
                  icon={RefreshCw}
                  disabled={busy || updatingSource}
                  onClick={() => void handleUpdateFromSource(false)}
                >
                  Update from source
                </Button>
              ) : null}
              {canEditSkill ? (
                <Button
                  size="sm"
                  variant="secondary"
                  icon={Pencil}
                  disabled={busy || updatingSource}
                  onClick={startEditing}
                >
                  Edit skill
                </Button>
              ) : null}
            </div>
          ) : null}
        </div>

        {editing ? (
          <div className="flex flex-col gap-3">
            <Field label="Name">
              <Input
                value={draftName}
                onChange={(event) => {
                  setDraftName(event.target.value);
                  if (editError) setEditError(null);
                }}
                disabled={savingEdit}
              />
            </Field>
            <Field wide label="Description">
              <Input
                value={draftDescription}
                onChange={(event) => setDraftDescription(event.target.value)}
                disabled={savingEdit}
              />
            </Field>
            <Field label="Instructions">
              <Textarea
                value={draftInstructions}
                onChange={(event) => {
                  setDraftInstructions(event.target.value);
                  if (editError) setEditError(null);
                }}
                rows={10}
                disabled={savingEdit}
              />
            </Field>
            {editError ? (
              <Text size="meta" tone="danger" role="alert" wrap>
                {editError}
              </Text>
            ) : null}
            <div className="flex items-center justify-end gap-2">
              <Button
                size="sm"
                variant="quiet"
                disabled={savingEdit}
                onClick={() => setEditing(false)}
              >
                Cancel
              </Button>
              <Button
                size="sm"
                variant="primary"
                disabled={savingEdit || !draftName.trim() || !draftInstructions.trim()}
                onClick={() => void handleSaveEdit()}
              >
                Save
              </Button>
            </div>
          </div>
        ) : displayedContent ? (
          <CodeBlock code={displayedContent} wrap className="max-h-72 overflow-y-auto" />
        ) : loadingContent ? (
          <PaneLoading label="Loading instructions" inline />
        ) : null}

        {canEditSkill && item.onSaveEdit ? (
          <SkillHistorySection
            skillId={item.id}
            skillName={item.name}
            currentContent={displayedContent}
            versionTick={historyTick}
            onRestore={async (content) => {
              const parsed = splitSkillMarkdown(content, item.name, item.description ?? "");
              await item.onSaveEdit!({
                name: parsed.name || item.name,
                description: parsed.description,
                instructions: parsed.instructions,
              });
              setHistoryTick((t) => t + 1);
              if (onReadContent) {
                void onReadContent(item.id)
                  .then(setContentView)
                  .catch(() => undefined);
              }
            }}
          />
        ) : null}
      </div>
      <AlertDialog
        open={confirmOverwrite !== null}
        onOpenChange={(open) => {
          if (!open) setConfirmOverwrite(null);
        }}
      >
        <AlertDialogContent size="sm">
          <AlertDialogHeader>
            <AlertDialogTitle>Replace local edits?</AlertDialogTitle>
            <AlertDialogDescription>{confirmOverwrite}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={updatingSource}>Cancel</AlertDialogCancel>
            <AlertDialogAction
              loading={updatingSource}
              onClick={() => void handleUpdateFromSource(true)}
            >
              Replace
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
