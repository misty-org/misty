import { useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  Button,
  Checkbox,
  CopyButton,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  OptionSelect,
  PaneLoading,
  Text,
} from "@misty/ui";
import { containsReviewCredential } from "@/features/agents/conversations/composer/review_credentials";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { onSpaceWindowSwitch, useProfileWindowStore } from "@/features/app-windows";
import { DEFAULT_HANDOFF_TOKEN_CAP } from "./handoff_budget";
import { readEarlierHandoff, saveHandoffDraft } from "./handoff_page";
import { handoffPreview, type HistoryScope } from "./handoff_history";
import {
  handoffTargets,
  startHandoff,
  type HandoffDraft,
  type HandoffTarget,
} from "./portable_handoff";
import type { FileReviewState } from "./private_file_run";
import { usePrivateOutput } from "./PrivateFileReview";

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));
export function PortableHandoff({
  review: original,
  onClose,
  visible,
}: {
  review: HandoffDraft;
  onClose: () => void;
  visible: boolean;
}) {
  const [earlier, setEarlier] = useState<HandoffDraft>();
  const review = earlier ?? original;
  const [pending, setPending] = useState<"loading" | "saving">();
  const request = useRef<AbortController>(undefined);
  const [saved, setSaved] = useState<{ prompt: string; answer: string }>();
  const [targets, setTargets] = useState<HandoffTarget[]>();
  const [id, setId] = useState("");
  const [scope, setScope] = useState<HistoryScope>("loaded");
  const [cap, setCap] = useState(DEFAULT_HANDOFF_TOKEN_CAP);
  const [error, setError] = useState("");
  const [state, setState] = useState<FileReviewState>();
  const active = useRef(false);
  const mounted = useRef(false);
  const stop = useRef<() => Promise<void>>(undefined);
  const close = useRef(onClose);
  close.current = onClose;
  useLayoutEffect(() => {
    let live = true;
    mounted.current = true;
    const cancel = () => {
      live = false;
      mounted.current = false;
      active.current = false;
      request.current?.abort();
      request.current = undefined;
      void stop.current?.();
      stop.current = undefined;
    };
    const dismiss = () => {
      cancel();
      close.current();
    };
    const leave = onSpaceWindowSwitch(dismiss);
    const profile = useProfileWindowStore.subscribe((next, prev) => {
      if (next.windowId !== prev.windowId || next.profile.id !== prev.profile.id) dismiss();
    });
    window.addEventListener(apiSessionInvalidEvent, dismiss);
    void handoffTargets(original).then(
      (options) => {
        if (!live) return;
        setTargets(options);
        setId(options[0]?.id ?? "");
        if (!options.length)
          setError(
            "No eligible model. Check for an updated desktop host and an enabled local Claude Code or Codex agent in this project.",
          );
      },
      (reason) => {
        if (live) setError(message(reason));
      },
    );
    return () => {
      cancel();
      leave();
      profile();
      window.removeEventListener(apiSessionInvalidEvent, dismiss);
    };
  }, [original]);
  const target = targets?.find((item) => item.id === id);
  const preview = useMemo(() => {
    if (!target) return;
    try {
      return handoffPreview(review, target, scope, cap);
    } catch (reason) {
      return { error: message(reason) };
    }
  }, [review, target, scope, cap]);
  const live = state?.phase === "running";
  const busy = live || state?.phase === "preparing";
  const check = (runId: string) => {
    if (!mounted.current || !active.current || !runId || !live || state.runId !== runId || !target)
      throw Error("This local handoff is no longer running.");
    target.verifyOwner();
  };
  const { answer, content } = usePrivateOutput(state, live, check, () => mounted.current, setError);
  const result = state?.phase === "completed" ? answer : "";
  const access = async (kind: "loading" | "saving") => {
    if (!mounted.current || request.current || busy || !target) return;
    const controller = new AbortController();
    request.current = controller;
    setPending(kind);
    setError("");
    try {
      if (kind === "loading") {
        const page = await readEarlierHandoff(review, controller.signal);
        if (!controller.signal.aborted) {
          setEarlier(page);
          if (typeof scope === "object") setScope({ items: [] });
        }
      } else if (preview && !("error" in preview)) {
        await saveHandoffDraft(review, target, preview.prompt, result, controller.signal);
        if (!controller.signal.aborted) setSaved({ prompt: preview.prompt, answer: result });
      }
    } catch (reason) {
      if (!controller.signal.aborted) setError(message(reason));
    } finally {
      if (request.current === controller) {
        request.current = undefined;
        setPending(undefined);
      }
    }
  };
  const launch = () => {
    if (
      !mounted.current ||
      request.current ||
      stop.current ||
      !target ||
      !preview ||
      "error" in preview
    )
      return;
    setError("");
    stop.current = startHandoff(review, target, scope, cap, preview.prompt, (next) => {
      if (!mounted.current) return;
      active.current = next.phase === "running";
      setState(next);
    });
  };
  if (!visible) return null;
  const issue = error || state?.error || (preview && "error" in preview ? preview.error : "");
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) onClose();
      }}
    >
      <DialogContent
        size="lg"
        layout="scroll"
        hideClose={busy}
        onPointerDownOutside={(event) => event.preventDefault()}
      >
        <DialogHeader>
          <DialogTitle>Hand off to a local model</DialogTitle>
          <DialogDescription>
            Review the prompt for a fresh {review.input.planning ? "plan" : "supervised"} session.
            Your CLI may send this text to its provider. The original chat and draft stay intact.
            Nothing posts to either channel.
          </DialogDescription>
        </DialogHeader>
        <DialogBody className="grid content-start gap-3">
          {!targets && !error && <PaneLoading label="Checking local models" inline />}
          {target && (
            <>
              <OptionSelect
                aria-label="Destination agent and model"
                value={id}
                disabled={!!state || !!pending}
                onValueChange={setId}
                options={targets!.map((item) => ({ value: item.id, label: item.name }))}
              />
              <div className="flex flex-wrap gap-2">
                <OptionSelect
                  aria-label="History to include"
                  disabled={!!state || !!pending}
                  value={typeof scope === "object" ? "picked" : scope}
                  onValueChange={(value) =>
                    setScope(value === "picked" ? { items: [] } : (value as HistoryScope))
                  }
                  options={[
                    { value: "loaded", label: "Loaded messages and outcomes" },
                    { value: "conversation", label: "Messages only" },
                    { value: "recent", label: "Latest exchange" },
                    { value: "picked", label: "Choose messages" },
                  ]}
                />
                <OptionSelect
                  aria-label="History budget"
                  disabled={!!state || !!pending}
                  value={String(cap)}
                  onValueChange={(value) => setCap(Number(value))}
                  options={[1024, 4096, DEFAULT_HANDOFF_TOKEN_CAP].map((n) => ({
                    value: String(n),
                    label: "Up to " + n.toLocaleString() + " history tokens",
                  }))}
                />
              </div>
              {review.hasOlder && !state && (
                <div className="grid gap-1">
                  <Text wrap tone="muted" size="meta">
                    Earlier messages are unloaded. Loading adds up to 50 to this review
                    {typeof scope === "object" ? " and resets your selection" : ""}.
                  </Text>
                  <Button
                    variant="quiet"
                    disabled={!!pending}
                    onClick={() => void access("loading")}
                  >
                    Load earlier messages
                  </Button>
                </div>
              )}
              {typeof scope === "object" && !state && (
                <div
                  className="grid max-h-48 content-start gap-2 overflow-y-auto"
                  role="group"
                  aria-label="Choose history"
                >
                  {review.messages.map((item) => (
                    <label
                      key={item.itemId}
                      className="flex min-w-0 cursor-pointer items-center gap-2"
                    >
                      <Checkbox
                        checked={scope.items.includes(item.itemId)}
                        disabled={!!pending}
                        onCheckedChange={(checked) =>
                          setScope({
                            items: checked
                              ? [...scope.items, item.itemId]
                              : scope.items.filter((id) => id !== item.itemId),
                          })
                        }
                      />
                      <Text size="meta">
                        {item.itemId}. {item.role},{" "}
                        {containsReviewCredential(item.text)
                          ? "Sensitive message"
                          : item.text.slice(0, 120)}
                      </Text>
                    </label>
                  ))}
                </div>
              )}
              <Text wrap size="meta" tone="muted" className="whitespace-pre-wrap">
                Agent profile{"\n"}
                {containsReviewCredential(target.instructions)
                  ? "Sensitive profile"
                  : target.instructions}
              </Text>
            </>
          )}
          {preview && !("error" in preview) && (
            <>
              <Text wrap size="meta" tone="muted">
                {preview.count} included, {preview.omitted} omitted. {preview.cost.toLocaleString()}{" "}
                of {preview.budget.toLocaleString()} history bytes reserved
              </Text>
              <Text wrap className="whitespace-pre-wrap break-words">
                {preview.prompt}
              </Text>
            </>
          )}
          {pending && (
            <PaneLoading label={pending === "loading" ? "Earlier messages" : "Saving draft"} row />
          )}
          {state && (
            <Text role="status" wrap size="meta" tone="muted">
              {state.phase === "completed" ? "Copy the result before closing." : state.phase}
            </Text>
          )}
          {issue && (
            <Text role="alert" wrap tone="danger">
              {issue}
            </Text>
          )}
          {content}
          {target &&
            preview &&
            !("error" in preview) &&
            (!state || (state.phase === "completed" && result)) &&
            (saved?.prompt === preview.prompt && saved.answer === result ? (
              <Text role="status" tone="muted" size="meta" wrap>
                Saved in Local drafts on this device.
              </Text>
            ) : (
              <Button variant="quiet" disabled={!!pending} onClick={() => void access("saving")}>
                {result
                  ? "Save prompt and result as a local draft"
                  : "Save prompt as a local draft"}
              </Button>
            ))}
        </DialogBody>
        <DialogFooter>
          {answer && <CopyButton label="Copy result" value={answer} />}
          {busy ? (
            <Button onClick={() => void stop.current?.()}>Stop</Button>
          ) : (
            <Button variant="quiet" onClick={onClose}>
              Back to draft
            </Button>
          )}
          {!state && (
            <Button
              variant="primary"
              disabled={!!pending || !preview || "error" in preview}
              onClick={launch}
            >
              Start handoff
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
