// T3 PullRequestDetailPanel.copyFromShortcut (3230a8a3).
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { useRef } from "react";
import { Hash, ListChecks } from "lucide-react";
import { notify, type ActionBarItem, type ItemTone } from "@misty/ui";
import type { ForgePullRequest } from "@/features/agents/project_repository";
import { useShortcutHandler, useShortcutLabel } from "@/features/shortcuts";

export function reviewBadge(decision?: string | null): { label: string; tone: ItemTone } | null {
  if (!decision) return null;
  if (decision === "APPROVED") return { label: "Approved", tone: "green" };
  if (decision === "CHANGES_REQUESTED") return { label: "Changes requested", tone: "red" };
  if (decision === "REVIEW_REQUIRED") return { label: "Review required", tone: "amber" };
  return { label: decision.replace(/_/g, " "), tone: "blue" };
}

export function prStateTone(pr: ForgePullRequest): ItemTone | undefined {
  const state = pr.state.toLowerCase();
  if (state === "merged") return "violet";
  if (state === "closed") return "red";
  if (pr.isDraft) return undefined;
  return "green";
}

export function usePullRequestNumber(number: number, loading: boolean, hasChecks = false) {
  const root = useRef<HTMLDivElement>(null);
  const shortcut = useShortcutLabel("pullRequest.copyNumber");
  const disabled = loading || !Number.isSafeInteger(number) || number < 1;
  const copy = async () => {
    if (disabled) return;
    try {
      await navigator.clipboard.writeText("#" + number);
      notify({ message: "Copied pull request number." });
    } catch {
      notify({ message: "Couldn’t copy the pull request number.", tone: "error" });
    }
  };
  const available = () => {
    const element = root.current;
    return (
      !disabled &&
      !!element?.isConnected &&
      !!element.getClientRects().length &&
      element.contains(document.activeElement) &&
      !document.activeElement?.closest("[data-tab-kept],[hidden],[inert],[aria-hidden=true]") &&
      !document.querySelector(
        "[data-misty-dictating],[role=dialog]:not([data-state=closed]),[role=menu],[role=alertdialog],[data-misty-layer-portal]:not([data-state=closed])",
      )
    );
  };
  useShortcutHandler(
    "pullRequest.copyNumber",
    ({ event }) => {
      if (
        event.target !== document.activeElement ||
        event.repeat ||
        event.isComposing ||
        event.keyCode === 229
      )
        return false;
      void copy();
    },
    available,
  );
  const revealChecks = useRef<(() => void) | null>(null);
  const showChecks = () => revealChecks.current?.();
  useShortcutHandler(
    "workspace.show_checks",
    showChecks,
    () => hasChecks && !!revealChecks.current && available(),
  );
  const checksShortcut = useShortcutLabel("workspace.show_checks");
  const checksItem: ActionBarItem | undefined = hasChecks
    ? {
        id: "show-checks",
        icon: ListChecks,
        label: "Show checks",
        priority: 1,
        shortcut: checksShortcut || undefined,
        disabled,
        onSelect: showChecks,
      }
    : undefined;
  const numberItem: ActionBarItem = {
    id: "copy-number",
    icon: Hash,
    label: "Copy pull request number",
    priority: 0,
    shortcut: shortcut || undefined,
    disabled,
    onSelect: copy,
  };
  return { root, numberItem, checksItem, revealChecks };
}
