import { useLayoutEffect, useRef, useState } from "react";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { onSpaceWindowSwitch, useProfileWindowStore } from "@/features/app-windows";
import { Button, ComposerFileReview, Text } from "@misty/ui";
import { MistyMessageAttachments } from "@/features/agents/conversations/composer/MistyMessageAttachments";
import { respondToPlan } from "@/features/agents/conversations/view/engine/engine_api";
import { EngineQuestionCard } from "@/features/agents/conversations/view/engine/EngineQuestionCard";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { TurnItemsBody, useTurnItemsView } from "@/features/agents/turns/TurnItemsBody";
import { answerHere, TurnAnswersContext } from "@/features/agents/turns/turn_answers";
import { ReviewDraftContext } from "@/features/agents/turns/turn_review";
import { turnView } from "@/features/agents/turns/turn_view";
import {
  runPrivateFiles,
  providerForFileReview,
  type FileReview,
  type FileReviewState,
} from "./private_file_run";

const messageOf = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

export function PrivateFileReview({
  review,
  agentName,
  onClose,
  onClear,
}: {
  review: FileReview;
  agentName: string;
  onClose: () => void;
  onClear: () => void;
}) {
  const [provider, setProvider] = useState<string>();
  const [state, setState] = useState<FileReviewState>();
  const [error, setError] = useState("");
  const [stopping, setStopping] = useState(false);
  const stop = useRef<() => Promise<void>>(undefined);
  const mounted = useRef(false);
  const active = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    let valid = true;
    void providerForFileReview(review).then(
      (engine) => {
        if (valid) setProvider(engine);
      },
      (reason) => {
        if (valid) setError(messageOf(reason));
      },
    );
    return () => {
      valid = false;
      mounted.current = false;
      active.current = false;
      void stop.current?.().catch(() => undefined);
    };
  }, [review]);
  // An inactive tab can remain mounted. Close the portal on an identity
  // change even while the CLI is waiting for input and emitting no events.
  useLayoutEffect(() => {
    const dismiss = () => {
      active.current = false;
      void stop.current?.();
      onClose();
    };
    const leaveSpace = onSpaceWindowSwitch(dismiss);
    const leaveProfile = useProfileWindowStore.subscribe((next, previous) => {
      if (next.windowId !== previous.windowId || next.profile.id !== previous.profile.id) dismiss();
    });
    window.addEventListener(apiSessionInvalidEvent, dismiss);
    return () => {
      leaveSpace();
      leaveProfile();
      window.removeEventListener(apiSessionInvalidEvent, dismiss);
    };
  }, [onClose]);
  const launch = () => {
    if (!mounted.current || stop.current || !provider) return;
    stop.current = runPrivateFiles(review, provider, (next) => {
      if (!mounted.current) return;
      active.current = next.phase === "running";
      setState(next);
    });
  };
  const cancel = async () => {
    active.current = false;
    setStopping(true);
    setError("");
    try {
      await stop.current?.();
    } catch (reason) {
      if (mounted.current) setError(messageOf(reason));
    } finally {
      if (mounted.current) setStopping(false);
    }
  };
  const clear = () => {
    try {
      review.verify();
      onClear();
      onClose();
    } catch (reason) {
      setError(messageOf(reason));
    }
  };
  const name = provider === "claude" ? "Claude Code" : provider === "codex" ? "Codex" : "Your CLI";
  const live = state?.phase === "running" && !stopping;
  const runId = state?.runId;
  const check = (id: string) => {
    if (!mounted.current || !active.current || !live || !id || id !== runId)
      throw new Error("This local run is no longer active.");
    review.verify();
  };
  const { answer, content } = usePrivateOutput(
    state,
    live,
    check,
    () => mounted.current,
    setError,
    true,
  );
  const permission = review.input.planning ? "plan mode" : "supervised mode";
  return (
    <ComposerFileReview
      title={`Review files with ${agentName}`}
      description={`This starts a separate session on this Mac in ${permission}. ${name} receives the prompt and files and may send them to its provider. Nothing is posted to the channel. Results appear only here.`}
      prompt={review.prompt}
      attachments={<MistyMessageAttachments attachments={review.input.files} />}
      canRun={!!provider}
      phase={state?.phase}
      stopping={stopping}
      error={error || state?.error}
      answer={answer}
      onRun={launch}
      onStop={() => void cancel()}
      onClose={onClose}
      onClear={clear}
    >
      {content}
    </ComposerFileReview>
  );
}

export function usePrivateOutput(
  state: FileReviewState | undefined,
  live: boolean,
  check: (runId: string) => void,
  mounted: () => boolean,
  setError: (reason: string) => void,
  privateFiles = false,
) {
  const runId = state?.runId;
  const [deferred, setDeferred] = useState<string>();
  const engine = turnView(state?.items);
  // A separate private session may produce a native plan request. Do not use
  // the shared plan approval path, which also changes the chat's permissions.
  const deferPlan = async (id: string, planId: string) => {
    try {
      check(id);
      setDeferred(planId);
      await respondToPlan(planId, "defer");
    } catch (reason) {
      if (mounted()) {
        setDeferred(undefined);
        setError(messageOf(reason));
      }
    }
  };
  const view = useTurnItemsView(engine?.items ?? []);
  const text = view.segments
    .filter((s) => s.kind === "text")
    .map((s) => s.text)
    .join("\n\n");
  const fallback = text ? "" : state?.message.content;
  const answer = [text || fallback, engine?.plan?.markdown].filter(Boolean).join("\n\n");
  return {
    answer,
    content: (
      <>
        {runId && engine && (
          <ReviewDraftContext.Provider value={undefined}>
            <TurnAnswersContext.Provider
              value={{
                mayAnswer: (id) => live && id === runId,
                answer: async (id, requestId, decision) => {
                  check(id);
                  await answerHere(id, requestId, decision);
                },
                notesInComposer: false,
              }}
            >
              <TurnItemsBody
                runId={runId}
                view={view}
                engine={engine}
                live={live}
                asks={
                  live &&
                  engine.questions.map((item) => (
                    <EngineQuestionCard
                      key={item.id}
                      item={item}
                      runId={runId}
                      checkRun={check}
                      privateFiles={privateFiles}
                    />
                  ))
                }
              />
            </TurnAnswersContext.Provider>
          </ReviewDraftContext.Provider>
        )}
        {fallback && <MistyMarkdown>{fallback}</MistyMarkdown>}
        {engine?.plan?.markdown && <MistyMarkdown>{engine.plan.markdown}</MistyMarkdown>}
        {live && runId && engine?.plan?.review.state === "waiting" && (
          <div>
            <Button
              disabled={deferred === engine.plan.planId}
              onClick={() => void deferPlan(runId, engine.plan!.planId)}
            >
              Defer plan
            </Button>
          </div>
        )}
        {state?.phase === "completed" && !answer && (
          <Text as="p" wrap>
            The CLI completed without a text response.
          </Text>
        )}
      </>
    ),
  };
}
