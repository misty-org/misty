import { useEffect, useState } from "react";
import { Button, ComposerStatusRow, MenuItem } from "@misty/ui";
import { ArrowRightLeft, GitCompareArrows, GitBranch } from "lucide-react";
import { isMobileApp } from "@/shared/platform/mobile";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { ThreadPlace } from "@/features/agents/channel-threads/thread_types";
import { supportsFileReview } from "@/features/agents/channel-threads/attachment_access";
import type { PromptStashEntry } from "@/features/agents/conversations/composer/prompt_stash";
import type { useGlobalMistyAttachments } from "@/features/agents/conversations/composer/use_global_misty_attachments";
import { useChatChoices } from "@/features/agents/conversations/composer/controls/composer_choices";
import { useEngineModels } from "@/features/agents/conversations/composer/controls/ComposerControls";
import { PrivateFileReview } from "@/features/agents/channel-threads/PrivateFileReview";
import { PortableHandoff } from "@/features/agents/channel-threads/PortableHandoff";
import {
  handoffDraft,
  type HandoffDraft,
} from "@/features/agents/channel-threads/portable_handoff";
import { useKeptComparison } from "@/features/agents/channel-threads/comparison_session";
import { ModelComparison } from "@/features/agents/channel-threads/ModelComparison";
import {
  comparisonDraft,
  providerDraft,
  type Comparison,
} from "@/features/agents/channel-threads/model_comparison";
import { effectiveEffort } from "@/features/agents/conversations/composer/controls/engine_options";
import {
  captureFileReview,
  type FileReview,
} from "@/features/agents/channel-threads/private_file_run";

import { DraftWorkspace } from "@/features/agents/channel-threads/DraftWorkspace";
import { draftWorkspace } from "@/features/agents/channel-threads/draft_workspace";
import type { WorkspacePickerKey } from "@/features/agents/conversations/composer/use_composer_controls_shortcuts";

export function usePrivateComposer({
  accountId,
  privateFilePlace,
  otherDevice,
  privateChannel,
  conversationId,
  draftScope,
  draft,
  reply,
  attachments,
  engine,
  planning,
  browserAttached,
  mode,
  sendable,
  disabled,
  reportError,
  agentName,
  shown,
  onClear,
}: {
  accountId: string;
  privateFilePlace?: ThreadPlace;
  otherDevice: boolean;
  privateChannel: boolean;
  conversationId: string;
  draftScope: string;
  draft: string;
  reply: PromptStashEntry["reply"];
  attachments: ReturnType<typeof useGlobalMistyAttachments>;
  engine: string;
  planning: boolean;
  browserAttached: boolean;
  mode: boolean;
  sendable: boolean;
  disabled: boolean;
  reportError: (message: string) => void;
  agentName: string;
  shown: boolean;
  onClear: () => void;
}) {
  const privateFiles = !!privateFilePlace && attachments.attachments.length > 0;
  const [review, setReview] = useState<FileReview>();
  const [selection, setSelection] = useState<{ scope: string; engine: string; ids: string[] }>();
  const [workspace, setWorkspace] = useState<{
    scope: string;
    action: WorkspacePickerKey;
    draft: ReturnType<typeof draftWorkspace>;
  }>();
  const [handoff, setHandoff] = useState<HandoffDraft>();
  const [pendingComparison, setComparison] = useState<Comparison>();
  const kept = useKeptComparison(accountId, privateFilePlace);
  const comparison =
    pendingComparison ??
    (kept && kept.engine === engine && kept.input.planning === planning ? kept : undefined);
  const selected = selection?.scope === draftScope ? selection.ids : undefined;
  const comparing = !!selected?.length;
  const canCompare =
    !!privateFilePlace &&
    !otherDevice &&
    privateChannel &&
    supportsFileReview(engine) &&
    hasTauriInternals() &&
    !isMobileApp();
  const choices = useChatChoices(conversationId);
  const models = useEngineModels(engine);

  const handoffHere =
    handoff &&
    canCompare &&
    handoff.input.accountId === accountId &&
    handoff.input.place.threadId === conversationId &&
    handoff.input.place.channelId === privateFilePlace?.channelId &&
    handoff.input.place.spaceId === privateFilePlace.spaceId &&
    handoff.input.place.agentId === privateFilePlace.agentId &&
    handoff.input.place.projectId === privateFilePlace.projectId &&
    handoff.engine === engine &&
    handoff.input.planning === planning;
  useEffect(() => {
    if (handoff && !handoffHere) setHandoff(undefined);
  }, [handoff, handoffHere]);
  const providerBlocked =
    !sendable ||
    !draft.trim() ||
    !!reply ||
    browserAttached ||
    comparing ||
    !!review ||
    !!comparison ||
    !!handoff;
  const handoffBlocked = providerBlocked || privateFiles;
  const canChoose =
    canCompare &&
    privateFilePlace?.projectId &&
    mode &&
    shown &&
    !handoffBlocked &&
    !disabled &&
    !!models;
  const workspaceHere =
    workspace &&
    canChoose &&
    workspace.scope === draftScope &&
    workspace.draft.review.engine === engine &&
    workspace.draft.review.input.planning === planning &&
    workspace.draft.review.input.draft === draft &&
    workspace.draft.review.input.accountId === accountId &&
    workspace.draft.review.input.place.projectId === privateFilePlace?.projectId &&
    workspace.draft.review.input.place.agentId === privateFilePlace?.agentId &&
    workspace.draft.review.input.place.spaceId === privateFilePlace?.spaceId &&
    workspace.draft.review.input.place.channelId === privateFilePlace?.channelId &&
    workspace.draft.review.input.place.threadId === conversationId;
  useEffect(() => {
    if (workspace && !workspaceHere) setWorkspace(undefined);
  }, [workspace, workspaceHere]);
  const openWorkspace =
    canChoose && !workspace && privateFilePlace
      ? (action: WorkspacePickerKey) => {
          try {
            setWorkspace({
              action,
              scope: draftScope,
              draft: draftWorkspace(
                { accountId, place: privateFilePlace, draft, reply, planning },
                engine,
              ),
            });
          } catch (reason) {
            reportError(reason instanceof Error ? reason.message : String(reason));
          }
        }
      : undefined;
  const openHandoff = () => {
    if (handoffBlocked || !canCompare || !privateFilePlace) return;
    try {
      setHandoff(
        handoffDraft({ accountId, place: privateFilePlace, draft, reply, planning }, engine),
      );
    } catch (reason) {
      reportError(reason instanceof Error ? reason.message : String(reason));
    }
  };
  const openProviders = () => {
    if (providerBlocked || !canCompare || !privateFilePlace || !mode) return;
    try {
      setComparison(
        providerDraft(
          {
            accountId,
            place: privateFilePlace,
            draft,
            reply,
            planning,
            files: attachments.attachments,
          },
          engine,
        ),
      );
    } catch (reason) {
      reportError(reason instanceof Error ? reason.message : String(reason));
    }
  };
  const comparisonHere =
    comparison &&
    privateFilePlace &&
    canCompare &&
    comparison.input.accountId === accountId &&
    comparison.input.place.threadId === conversationId &&
    comparison.input.place.channelId === privateFilePlace.channelId &&
    comparison.input.place.spaceId === privateFilePlace.spaceId &&
    comparison.input.place.agentId === privateFilePlace.agentId &&
    comparison.input.place.projectId === privateFilePlace.projectId &&
    comparison.input.planning === planning &&
    comparison.engine === engine;
  useEffect(() => {
    if (comparison && !comparisonHere) setComparison(undefined);
  }, [comparison, comparisonHere]);
  const sameDraft =
    review &&
    privateFiles &&
    review.input.accountId === accountId &&
    review.input.place.threadId === privateFilePlace.threadId &&
    review.input.place.channelId === privateFilePlace.channelId &&
    review.input.place.agentId === privateFilePlace.agentId &&
    review.input.place.spaceId === privateFilePlace.spaceId &&
    review.input.files === attachments.attachments &&
    review.input.draft === draft &&
    review.input.reply === reply &&
    review.input.planning === planning;
  useEffect(() => {
    if (review && !sameDraft) setReview(undefined);
  }, [review, sameDraft]);
  const sendIfReady = (submit: () => void) => {
    if (!sendable || review || comparison || handoff || workspace) return;
    if (comparing && selected) {
      if (
        !canCompare ||
        !privateFilePlace ||
        selection?.engine !== engine ||
        !models ||
        browserAttached ||
        !mode
      ) {
        reportError(
          "Use the original CLI in a private local chat and remove the browser to compare models.",
        );
        return;
      }
      try {
        setComparison(
          comparisonDraft(
            {
              accountId,
              place: privateFilePlace,
              files: attachments.attachments,
              draft,
              reply,
              planning,
            },
            engine,
            selected.map((id) => {
              const model = models.find((item) => item.id === id);
              if (!model) throw new Error("The model list changed. Select the models again.");
              return {
                id,
                name: model.label,
                effort: effectiveEffort({
                  engine,
                  modelId: id,
                  model,
                  chosen: choices.model === id ? choices.effort : undefined,
                }),
              };
            }),
          ),
        );
      } catch (reason) {
        reportError(reason instanceof Error ? reason.message : String(reason));
      }
      return;
    }
    if (privateFiles) {
      if (browserAttached) {
        reportError("Remove the browser before starting a private file run.");
        return;
      }
      setReview(
        captureFileReview({
          place: privateFilePlace,
          accountId,
          draft,
          files: attachments.attachments,
          reply,
          planning,
        }),
      );
      return;
    }
    submit();
  };
  return {
    openWorkspace,
    active: !!review || !!comparison || !!handoff || !!workspace,
    sendIfReady,
    dialog: (
      <>
        {workspace && workspaceHere && models && (
          <DraftWorkspace
            key={`workspace:${draftScope}`}
            workspace={workspace.draft}
            action={workspace.action}
            models={models}
            choices={choices}
            onClose={() => setWorkspace(undefined)}
          />
        )}
        {review && sameDraft && (
          <PrivateFileReview
            key={`review:${draftScope}`}
            review={review}
            agentName={agentName}
            onClose={() => setReview(undefined)}
            onClear={onClear}
          />
        )}
        {handoff && handoffHere && (
          <PortableHandoff
            key={`handoff:${draftScope}`}
            review={handoff}
            visible={shown}
            onClose={() => setHandoff(undefined)}
          />
        )}
      </>
    ),
    status:
      comparison && comparisonHere ? (
        <ModelComparison
          key={draftScope}
          review={comparison}
          visible={shown}
          onClose={() => setComparison(undefined)}
        />
      ) : selected?.length ? (
        <ComposerStatusRow
          label="Compare"
          actions={
            <Button variant="quiet" onClick={() => setSelection(undefined)}>
              Clear selection
            </Button>
          }
        >
          {selected.map((id) => models?.find((model) => model.id === id)?.label ?? id).join(", ")}
        </ComposerStatusRow>
      ) : null,
    item: canCompare && (
      <>
        {privateFilePlace?.projectId && (
          <MenuItem
            icon={GitBranch}
            label="Choose draft workspace"
            disabled={!openWorkspace}
            reason={
              openWorkspace
                ? undefined
                : "Write a plain text prompt and remove any files, reply, browser or comparison first."
            }
            onSelect={() => openWorkspace?.("workspace")}
          />
        )}
        <MenuItem
          icon={GitCompareArrows}
          label="Compare local providers"
          onSelect={openProviders}
          disabled={providerBlocked || !mode}
          reason={
            providerBlocked || !mode
              ? "Start with a plain text prompt and a ready local agent. Clear any existing model selection first."
              : undefined
          }
        />
        <MenuItem
          icon={ArrowRightLeft}
          label="Hand off to a local model"
          onSelect={openHandoff}
          disabled={handoffBlocked}
          reason={
            handoffBlocked
              ? "Write a plain text prompt and remove any files, reply, browser or comparison first."
              : undefined
          }
        />
      </>
    ),
    submitLabel: comparing
      ? "Review model comparison"
      : privateFiles
        ? "Review private run"
        : undefined,
    model: {
      models,
      choices,
      selectedModels: selected,
      onModelsChange: canCompare
        ? (ids: string[]) =>
            setSelection(ids.length ? { scope: draftScope, engine, ids } : undefined)
        : undefined,
      disabled: disabled || !!comparison || !!handoff,
    },
  };
}
