// T3 Code BranchToolbar.tsx and composerShortcuts.ts (3230a8a3,
// MIT © 2026 T3 Tools Inc.). No send or draft mutation in this surface.
import { useLayoutEffect, useRef, useState } from "react";
import { CopyButton, DraftWorkspaceDialog } from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { onSpaceWindowSwitch, useProfileWindowStore } from "@/features/app-windows";
import { invoke } from "@/native/invoke";
import type { EngineModel } from "@/features/agents/engines/engines_api";
import { effectiveEffort } from "@/features/agents/conversations/composer/controls/engine_options";
import type { WorkspacePickerKey } from "@/features/agents/conversations/composer/use_composer_controls_shortcuts";
import { namedModel } from "./comparison_providers";
import type { FileReviewState } from "./private_file_run";
import { usePrivateOutput } from "./PrivateFileReview";
import {
  MissingWorkspaceClone,
  runDraftWorkspace,
  workspaceChoices,
  type DraftWorkspace as Draft,
  type WorkspaceChoices,
} from "./draft_workspace";

const failure = (e: unknown) =>
  e instanceof Error ? e.message : "Reopen the workspace and review the checkout.";

export function DraftWorkspace({
  workspace,
  action,
  models,
  choices,
  onClose,
}: {
  workspace: Draft;
  action: WorkspacePickerKey;
  models: EngineModel[];
  choices: { model: string; effort: string };
  onClose(): void;
}) {
  const mounted = useRef(false);
  const stop = useRef<() => Promise<void>>(undefined);
  const close = useRef(onClose);
  close.current = onClose;
  const [missing, setMissing] = useState(false);
  const [options, setOptions] = useState<WorkspaceChoices>();
  const [state, setState] = useState<FileReviewState>();
  const [path, setPath] = useState<{ folder: string; thread: string }>();
  const [error, setError] = useState("");
  const { review } = workspace;
  const { engine } = review;
  const available = models.filter((model) => namedModel(model.id));
  const selected =
    available.find((model) => model.id === choices.model) ??
    (choices.model && choices.model !== "default"
      ? undefined
      : available.find((model) => model.default));
  useLayoutEffect(() => {
    mounted.current = true;
    let valid = true;
    const invalidate = () => {
      valid = false;
      mounted.current = false;
      void stop.current?.();
    };
    const dismiss = () => {
      invalidate();
      close.current();
    };
    const leave = onSpaceWindowSwitch(dismiss);
    const profile = useProfileWindowStore.subscribe((next, prev) => {
      if (next.windowId !== prev.windowId || next.profile.id !== prev.profile.id) dismiss();
    });
    window.addEventListener(apiSessionInvalidEvent, dismiss);
    void workspaceChoices(workspace).then(
      (rows) => {
        if (valid) setOptions(rows);
      },
      (reason) => {
        if (valid) {
          setError(failure(reason));
          setMissing(reason instanceof MissingWorkspaceClone);
        }
      },
    );
    return () => {
      invalidate();
      leave();
      profile();
      window.removeEventListener(apiSessionInvalidEvent, dismiss);
    };
  }, [workspace]);
  const locate = async () => {
    if (!mounted.current || !missing || state) return;
    setError("");
    setMissing(false);
    try {
      const rows = await workspaceChoices(workspace, true);
      if (mounted.current) setOptions(rows);
    } catch (reason) {
      if (mounted.current) {
        setError(failure(reason));
        setMissing(reason instanceof MissingWorkspaceClone);
      }
    }
  };
  const live = state?.phase === "running";
  const check = (id: string) => {
    if (!mounted.current || !live || !id || state.runId !== id)
      throw Error("This private worktree run ended.");
    review.verify();
  };
  const { answer, content } = usePrivateOutput(state, live, check, () => mounted.current, setError);
  function start(choice: { previous: boolean; branch: string; model: string }) {
    if (!mounted.current || stop.current || !options || state || error) return;
    const model = available.find((m) => m.id === choice.model);
    if (!model) {
      setError("Select a listed local model first.");
      return;
    }
    try {
      const effort = effectiveEffort({
        engine,
        modelId: model.id,
        model,
        chosen: choices.model === model.id ? choices.effort : undefined,
      });
      stop.current = runDraftWorkspace(
        options,
        { ...choice, model: { id: model.id, name: model.label, effort } },
        (next) => {
          if (mounted.current) setState(next);
        },
        (folder, thread) => {
          if (mounted.current) setPath({ folder, thread });
        },
      );
    } catch (reason) {
      setError(failure(reason));
    }
  }
  const show = async () => {
    try {
      review.verifyOwner();
      if (path && mounted.current) await invoke("chat_folder_show", { conversation: path.thread });
    } catch (reason) {
      if (mounted.current) setError(failure(reason));
    }
  };
  return (
    <DraftWorkspaceDialog
      action={action}
      prompt={review.prompt}
      provider={engine === "codex" ? "Codex" : "Claude Code"}
      permission={review.input.planning ? "plan" : "supervised"}
      clone={options?.folder}
      branches={options?.branches ?? []}
      previous={options?.previous}
      models={available.map((model) => ({
        value: model.id,
        label: model.label === model.id ? model.label : model.label + " (" + model.id + ")",
      }))}
      selected={selected?.id}
      phase={state?.phase}
      folder={path?.folder}
      error={error || state?.error}
      answer={answer && <CopyButton label="Copy private answer" value={answer} />}
      onLocate={missing ? () => void locate() : undefined}
      onShow={() => void show()}
      onClose={onClose}
      onRun={start}
      onStop={() => void stop.current?.()}
    >
      {content}
    </DraftWorkspaceDialog>
  );
}
