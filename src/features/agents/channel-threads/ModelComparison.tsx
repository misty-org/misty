// Adapted from T3 Code useMultipleModelSend.ts (3230a8a3, MIT © 2026 T3 Tools Inc.).
import { useLayoutEffect, useRef, useState } from "react";
import { useStore } from "zustand";
import {
  createBatch,
  keepComparison,
  keptComparison,
  comparisonActive as active,
  type ComparisonRow as Row,
} from "./comparison_session";
import {
  Button,
  ComparisonFileConsent,
  ComposerStatusRow,
  CopyButton,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  PaneLoading,
  Text,
} from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { onSpaceWindowSwitch, useProfileWindowStore } from "@/features/app-windows";
import { invoke } from "@/native/invoke";
import { MistyMessageAttachments } from "@/features/agents/conversations/composer/MistyMessageAttachments";
import { reviewedAgent } from "./comparison_providers";
import { ComparisonProviders } from "./ComparisonProviders";
import { usePrivateOutput } from "./PrivateFileReview";
import {
  comparisonRepository,
  selectComparisonClone,
  startComparisons,
  type Comparison,
  type ComparisonConsent,
  type ComparisonTarget,
  type Checkout,
} from "./model_comparison";

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));
function Result({
  review,
  target,
  row,
  stop,
  valid,
}: {
  review: Comparison;
  target: ComparisonTarget;
  row?: Row;
  stop: () => void;
  valid: () => boolean;
}) {
  const state = row?.state;
  const [error, setError] = useState("");
  const live = state?.phase === "running";
  const check = (id: string) => {
    if (!id || !valid() || !live || state.runId !== id)
      throw new Error("This model is no longer running.");
    review.verifyOwner();
    if (target.provider) reviewedAgent(review, target.provider);
  };
  const { answer, content } = usePrivateOutput(state, live, check, valid, setError);
  const show = async () => {
    try {
      review.verifyOwner();
      await invoke("chat_folder_show", { conversation: target.thread });
    } catch (reason) {
      setError(message(reason));
    }
  };
  return (
    <section aria-label={target.name} className="grid min-w-0 gap-2">
      <div className="flex min-w-0 items-center gap-2">
        <Text className="min-w-0 flex-1" wrap>
          {target.name}
        </Text>
        {state && (
          <Text role="status" tone="muted" size="meta">
            {state.phase}
          </Text>
        )}
        {answer && <CopyButton label={"Copy " + target.name + " result"} value={answer} />}
        {row?.folder && (
          <Button variant="quiet" onClick={() => void show()}>
            Show worktree
          </Button>
        )}
        {active(state) && (
          <Button onClick={stop} aria-label={"Stop " + target.name}>
            Stop
          </Button>
        )}
      </div>
      {target.provider && !state && (
        <div className="grid gap-1">
          <Text size="meta" wrap tone="muted">
            {target.engine} / {target.id}
            {target.effort ? ", " + target.effort + " effort" : ""}
          </Text>
          <Text size="meta" wrap className="whitespace-pre-wrap break-words">
            {target.provider.profile.filter(Boolean).join("\n")}
          </Text>
        </div>
      )}
      {row?.folder && (
        <Text className="break-all" wrap tone="muted" size="caption">
          {row.folder}
        </Text>
      )}
      {(error || state?.error) && (
        <Text role="alert" tone="danger" wrap>
          {error || state?.error}
        </Text>
      )}
      {content}
    </section>
  );
}

export function ModelComparison({
  review: initial,
  onClose,
  visible = true,
}: {
  review: Comparison;
  onClose: () => void;
  visible?: boolean;
}) {
  const [restored] = useState(() => keptComparison(initial));
  const [session] = useState(() => restored?.batch ?? createBatch());
  const rows = useStore(session.rows);
  const { stops, update } = session;
  const [review, setReview] = useState(initial);
  const choosing = review.crossProvider && !review.targets.length;
  const [consent, setConsent] = useState<ComparisonConsent | undefined>(restored?.consent);
  const [project, setProject] = useState<string>();
  const [url, setUrl] = useState("");
  const [checkout, setCheckout] = useState<Checkout | undefined>(restored?.checkout);
  const fileCount = review.input.files.length;
  const confirmSharing = review.crossProvider || fileCount > 0;
  const confirmed =
    !confirmSharing || (consent?.review === review && consent.checkout === checkout);
  const [error, setError] = useState("");
  const [picking, setPicking] = useState(false);
  const [open, setOpen] = useState(!restored);
  const mounted = useRef(false);
  const close = useRef(onClose);
  close.current = onClose;
  useLayoutEffect(() => {
    mounted.current = true;
    let live = true;
    const dismiss = () => {
      mounted.current = false;
      live = false;
      keptComparison(review)?.release();
      session.dispose();
      close.current();
    };
    const leave = onSpaceWindowSwitch(dismiss);
    const profile = useProfileWindowStore.subscribe((next, prev) => {
      if (next.windowId !== prev.windowId || next.profile.id !== prev.profile.id) dismiss();
    });
    window.addEventListener(apiSessionInvalidEvent, dismiss);
    if (!restored)
      void comparisonRepository(review).then(
        (value) => {
          if (live) {
            setProject(value);
            setUrl(value);
          }
        },
        (reason) => {
          if (live) setError(message(reason));
        },
      );
    return () => {
      mounted.current = false;
      live = false;
      if (session.stops.size && keptComparison(review)?.batch !== session) session.dispose();
      leave();
      profile();
      window.removeEventListener(apiSessionInvalidEvent, dismiss);
    };
  }, [review, restored, session]);
  const pick = async () => {
    if (picking || stops.size) return;
    setError("");
    setConsent(undefined);
    setPicking(true);
    try {
      const selected = await selectComparisonClone(review, url.trim());
      if (selected && mounted.current) setCheckout(selected);
    } catch (reason) {
      if (mounted.current) setError(message(reason));
    } finally {
      if (mounted.current) setPicking(false);
    }
  };
  const finish = () => {
    keptComparison(review)?.release();
    onClose();
  };
  const minimize = () => {
    if (!checkout) return;
    try {
      keepComparison({ review, batch: session, checkout, consent });
      setOpen(false);
    } catch (reason) {
      setError(message(reason));
    }
  };
  const started = Object.keys(rows).length > 0;
  const running = Object.values(rows).some((row) => active(row.state));
  const failed = review.targets.filter(
    (target) =>
      rows[target.thread]?.state?.phase === "failed" && !rows[target.thread]?.state?.runId,
  );
  const launch = () => {
    if (!checkout || !mounted.current || stops.size || picking || choosing || !confirmed) return;
    setError("");
    try {
      review.verify();
      const batch = startComparisons(
        review,
        checkout,
        started ? failed : review.targets,
        (target, state) => update(target, { state }),
        (target, folder) => update(target, { folder }),
        consent,
      );
      for (const { target, stop } of batch) stops.set(target.thread, stop);
    } catch (reason) {
      setError(message(reason));
    }
  };
  if (!visible) return null;
  if (!open)
    return (
      <ComposerStatusRow
        actions={
          <Button variant="quiet" onClick={() => setOpen(true)}>
            View results
          </Button>
        }
      >
        {running ? "Comparing models locally" : "Model comparison finished"}
      </ComposerStatusRow>
    );
  return (
    <Dialog
      open
      onOpenChange={(show) => {
        if (!show) {
          if (started) minimize();
          else onClose();
        }
      }}
    >
      <DialogContent
        size="lg"
        layout="scroll"
        hideClose={started}
        onPointerDownOutside={(event) => event.preventDefault()}
      >
        <DialogHeader>
          <DialogTitle>
            {choosing ? "Compare local providers" : "Compare " + review.targets.length + " models"}
          </DialogTitle>
          <DialogDescription>
            Each model runs locally in a new detached worktree from the same commit, in{" "}
            {review.input.planning ? "plan" : "supervised"} mode. Your CLI may send the prompt and
            code to its provider. Nothing posts to the channel.
          </DialogDescription>
        </DialogHeader>
        <DialogBody className="grid content-start gap-4">
          <Text wrap className="whitespace-pre-wrap">
            {review.prompt}
          </Text>
          {fileCount > 0 && <MistyMessageAttachments attachments={review.input.files} />}
          {project === undefined && !error && <PaneLoading row label="Checking project" />}
          {choosing && project !== undefined && (
            <ComparisonProviders
              draft={review}
              onReview={(next) => {
                setProject(undefined);
                setReview(next);
              }}
            />
          )}
          {!choosing && !started && project !== undefined && (
            <div className="grid gap-2">
              <Text tone="muted" size="meta" wrap>
                Link the local clone for this account. Only committed changes are included.
              </Text>
              <Input
                aria-label="Repository URL"
                value={url}
                readOnly={!!project}
                disabled={picking}
                placeholder="https://github.com/owner/repository"
                onChange={(e) => {
                  setUrl(e.target.value);
                  setCheckout(undefined);
                }}
              />
              <Button disabled={picking || !url.trim()} onClick={() => void pick()}>
                Locate local clone
              </Button>
              {picking && <PaneLoading label="Checking clone" row />}
            </div>
          )}
          {checkout && (
            <Text wrap size="meta" tone="muted">
              {checkout.folder} at {checkout.base.slice(0, 12)}
            </Text>
          )}
          {review.targets.map((target) => (
            <Result
              key={target.thread}
              review={review}
              target={target}
              row={rows[target.thread]}
              stop={() => void stops.get(target.thread)?.()}
              valid={() => mounted.current && stops.has(target.thread)}
            />
          ))}
          {!started && checkout && confirmSharing && (
            <ComparisonFileConsent
              providers={
                review.crossProvider
                  ? "both Claude Code and Codex"
                  : review.engine === "codex"
                    ? "Codex"
                    : "Claude Code"
              }
              fileCount={fileCount}
              disabled={picking}
              checked={confirmed}
              onChange={(checked) => setConsent(checked ? { review, checkout } : undefined)}
            />
          )}
          {error && (
            <Text role="alert" tone="danger" wrap>
              {error}
            </Text>
          )}
          {started && (
            <Text size="caption" wrap tone="muted">
              Worktrees stay on this device. Copy any results you want to keep before closing.
              Minimize to keep results here while switching chats in this window. Switching Spaces
              ends the comparison.
            </Text>
          )}
        </DialogBody>
        <DialogFooter>
          {started && (
            <Button variant="quiet" onClick={minimize}>
              Minimize
            </Button>
          )}
          {running ? (
            <Button
              onClick={() => {
                for (const stop of stops.values()) void stop();
              }}
            >
              Stop all
            </Button>
          ) : (
            <Button variant="quiet" onClick={finish}>
              {started ? "Close results" : "Back to draft"}
            </Button>
          )}
          {!started && !choosing && review.crossProvider && (
            <Button
              disabled={picking}
              onClick={() => {
                setError("");
                setConsent(undefined);
                setCheckout(undefined);
                setProject(undefined);
                setReview(initial);
              }}
            >
              Change models
            </Button>
          )}
          {!choosing && !running && (!started || failed.length > 0) && (
            <Button
              variant="primary"
              disabled={!checkout || picking || !confirmed}
              onClick={launch}
            >
              {started ? "Retry failed starts" : "Start comparisons"}
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
