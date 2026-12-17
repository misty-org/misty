// T3 Code composer-logic.ts, packages/shared/src/keybindings.ts, and
// useComposerSend.ts at 3230a8a3 (MIT © 2026 T3 Tools Inc.).
import {
  useContext,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKey,
} from "react";
import { ComposerAdvanceDialog, ComposerDeviceDialog, notify } from "@misty/ui";
import { advanceBinding } from "./composer_advance_keys";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { isMobileApp } from "@/shared/platform/mobile";
import { SideChatAccess } from "./side_chat_drafts";
import { containsReviewCredential } from "@/features/agents/conversations/composer/review_credentials";
import { useThreadStore } from "@/features/agents/channel-threads/thread_store";
import {
  isFirstDraft,
  planComposerAdvance,
  planComposerDevice,
  type SendReviewed,
} from "@/features/agents/channel-threads/composer_advance";
import { panelIdentity } from "@/features/agents/context-panel/panes/panel_thread";

interface Controls {
  accountId: string;
  scope: string;
  agent: string;
  engine: string;
  engineName: string;
  mode: string;
  settings: string;
  shown: boolean;
  enabled: boolean;
  canChooseDevice: boolean;
  working: boolean;
  requiresModifier: boolean;
  text: string;
  prompt: string;
  send: SendReviewed;
  reportError(message: string): void;
}

type Review = {
  plan: ReturnType<typeof planComposerAdvance | typeof planComposerDevice>;
  controls: Controls;
  field: HTMLTextAreaElement;
};

export function useComposerAdvance(input: Controls) {
  const target = useContext(SideChatAccess);
  const latest = useRef<Controls | null>(null);
  const lock = useRef<AbortController | null>(null);
  const [review, setReview] = useState<Review>();
  const [busy, setBusy] = useState(false);
  const identity = panelIdentity();
  const source = JSON.stringify([
    identity,
    input.accountId,
    input.scope,
    input.shown,
    target?.origin.agentId,
    target?.origin.projectId,
    target?.single,
    target?.writable,
  ]);
  useLayoutEffect(() => {
    latest.current = input;
    return () => {
      latest.current = null;
    };
  });
  useLayoutEffect(() => {
    setReview(undefined);
    setBusy(false);
    return () => {
      lock.current?.abort();
      lock.current = null;
    };
  }, [source]);
  const approve = async ({ plan, controls, field }: Review) => {
    if (lock.current) return;
    const controller = new AbortController();
    const { signal } = controller;
    lock.current = controller;
    setBusy(true);
    const shown = () => {
      const state = latest.current;
      return (
        !signal.aborted &&
        !!state?.shown &&
        state.scope === plan.scope &&
        field.isConnected &&
        !field.closest("[hidden],[data-tab-kept]") &&
        state.accountId === controls.accountId
      );
    };
    const ready = () => {
      const state = latest.current;
      return !!(
        shown() &&
        state &&
        ("choice" in plan ? state.canChooseDevice : state.enabled) &&
        !state.working &&
        state.engine === controls.engine &&
        state.settings === controls.settings &&
        state.mode === controls.mode &&
        state.prompt === controls.prompt &&
        field.value === controls.text
      );
    };
    let accepted = false;
    try {
      if ("choice" in plan) {
        await plan.apply(signal, ready);
        return;
      }
      const prepared = await plan.prepare(signal, ready);
      if (!prepared.valid()) throw Error();
      const result = await controls.send(prepared);
      if (!result) return;
      if (result === "unknown") {
        if (shown())
          controls.reportError(
            "Check this thread before retrying. Delivery could not be confirmed.",
          );
        return;
      }
      accepted = true;
      await plan.advance(signal, shown);
      notify({
        message: result === "queued" ? "Message queued" : "Message sent",
        action: { label: "Open", onSelect: plan.openOriginal },
      });
    } catch (error) {
      if (shown() && plan.validOwner())
        controls.reportError(
          "choice" in plan
            ? error instanceof Error &&
              error.message === "Remote control is unavailable for that computer."
              ? error.message
              : "The draft or available devices changed. Review the device menu again."
            : accepted
              ? "Your message was accepted, but the next thread could not open. Check the thread list."
              : "Couldn’t verify this private draft or computer. Check the thread before sending again.",
        );
    } finally {
      if (lock.current === controller) {
        lock.current = null;
        setBusy(false);
        setReview(undefined);
      }
    }
  };
  const onKeyDown = (event: ReactKey<HTMLTextAreaElement>) => {
    const field = event.currentTarget;
    if (
      !hasTauriInternals() ||
      isMobileApp() ||
      !input.shown ||
      input.working ||
      event.defaultPrevented ||
      event.target !== field ||
      document.activeElement !== field
    )
      return false;
    const origin = target?.origin;
    const row =
      origin &&
      useThreadStore
        .getState()
        .channels[origin.channelId]?.threads.find((r) => r.id === origin.threadId);
    const command = advanceBinding(event.nativeEvent, isFirstDraft(row), input.requiresModifier);
    if (!command) return false;
    event.preventDefault();
    event.stopPropagation();
    if (
      lock.current ||
      busy ||
      review ||
      field.disabled ||
      field.readOnly ||
      document.documentElement.dataset.shortcutCapture === "true" ||
      field.closest(
        "[inert],[hidden],[aria-hidden=true],[data-tab-kept],.xterm,.cm-editor,[data-browser-shortcuts]",
      ) ||
      document.querySelector(
        "[data-misty-dictating],[role=dialog]:not([data-state=closed]),[role=menu],[role=alertdialog],[data-misty-layer-portal]:not([data-state=closed])",
      )
    )
      return true;
    if (
      !target?.single ||
      !target.writable ||
      !target.openThread ||
      target.account !== input.accountId ||
      (command === "composer.cycleHost" ? !input.canChooseDevice : !input.enabled) ||
      (command !== "composer.cycleHost" && !input.text.trim()) ||
      input.text !== field.value ||
      input.text.trimStart().startsWith("/")
    ) {
      input.reportError(
        command === "composer.cycleHost"
          ? "Choose a device in a new private thread without attachments."
          : "Use an idle private thread with a text draft on this computer. Use the regular send control for other messages.",
      );
      return true;
    }
    if (containsReviewCredential(input.prompt)) {
      input.reportError("Remove credentials from your message before reviewing it.");
      return true;
    }
    try {
      const plan =
        command === "composer.cycleHost"
          ? planComposerDevice(target, input.engine)
          : planComposerAdvance(target, input.engine, command, input.prompt);
      if (plan.scope !== input.scope) throw Error();
      setReview({ plan, controls: input, field });
    } catch (reason) {
      input.reportError(
        command === "composer.cycleHost"
          ? "Check the device menu. Choose a new private thread with two ready computers you own."
          : reason instanceof Error && reason.message.startsWith("Choose this computer")
            ? reason.message
            : "Check this private thread and the selected computer before sending.",
      );
    }
    return true;
  };
  const active =
    review &&
    target?.single &&
    target.writable &&
    input.shown &&
    review.plan.scope === input.scope &&
    review.plan.identity === identity &&
    review.controls.accountId === input.accountId;
  if (!active) return { onKeyDown, dialog: null };
  const confirmation = {
    busy,
    onConfirm: () => void approve(review),
    onClose: () => {
      if (!lock.current) setReview(undefined);
    },
  };
  return {
    onKeyDown,
    dialog:
      "choice" in review.plan ? (
        <ComposerDeviceDialog
          {...confirmation}
          engine={review.controls.engineName}
          from={review.plan.choice.from + (review.plan.choice.fromLocal ? " (this computer)" : "")}
          to={review.plan.choice.name + (review.plan.choice.local ? " (this computer)" : "")}
        />
      ) : (
        <ComposerAdvanceDialog
          first={review.plan.first}
          destination={review.plan.destination?.title}
          agent={review.controls.agent}
          engine={review.controls.engineName}
          mode={review.controls.mode}
          prompt={review.controls.prompt}
          {...confirmation}
        />
      ),
  };
}
