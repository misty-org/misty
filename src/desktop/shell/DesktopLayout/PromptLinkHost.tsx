import { useLayoutEffect, useRef, useState } from "react";
import { PromptLinkReview } from "@misty/ui";
import {
  isAPISessionTransitioning,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { currentProfile, setBrowserWebviewsSuspended, spaceWindow } from "@/features/app-windows";
import {
  saveAndShowLocalDraft,
  createLinkedPromptDraft,
  listPrivateDraftChannels,
  listPrivateDraftModels,
  type PrivateDraftChannel,
} from "@/features/agents";
import { closePromptReview, usePromptReview, type PromptReview } from "@/shared/lib/prompt_review";

function current(review: PromptReview) {
  return (
    usePromptReview.getState().pending === review &&
    !isAPISessionTransitioning() &&
    review.account === readAPIAccountId() &&
    review.generation === readAPISessionGeneration() &&
    review.profile === currentProfile().id &&
    review.spaceId === spaceWindow().spaceId
  );
}

export function PromptLinkHost({
  account,
  space,
}: {
  account?: string;
  space?: { id: string; name: string };
}) {
  const review = usePromptReview((s) => s.pending);
  const visible =
    review && account === review.account && space?.id === review.spaceId && current(review);
  useLayoutEffect(() => {
    if (review && !visible) closePromptReview(review);
  }, [review, visible]);
  if (!review || !visible || !space) return null;
  return <Review key={review.id} review={review} spaceName={space.name} />;
}

// Adapted from T3 NewThreadLinkView. Only take suggestions from the link.
// The selected private channel determines the agent, workspace and project.
function Review({ review, spaceName }: { review: PromptReview; spaceName: string }) {
  const { link } = review;
  const pr = link.kind === "pull-request" ? link.pullRequest.url : undefined;
  const repository = link.kind === "pull-request" ? link.pullRequest.repository : link.repository;
  const [text, setText] = useState(() => [link.prompt?.text, pr].filter(Boolean).join("\n\n"));
  const [options, setOptions] = useState<PrivateDraftChannel[]>();
  const [target, setTarget] = useState("");
  const [busy, setBusy] = useState<"loading" | "creating" | "saving" | "models">();
  const [models, setModels] = useState<Awaited<ReturnType<typeof listPrivateDraftModels>>>();
  const [model, setModel] = useState("");
  const chosen = options?.find((item) => item.channelId === target);
  const provider =
    link.kind === "new" && link.provider === "claudeagent"
      ? "claude"
      : link.kind === "new"
        ? link.provider
        : null;
  const requested =
    link.kind === "new" && (!provider || provider === chosen?.engine) ? link.model : null;
  const matching = options?.filter((item) => item.matchedRepository).length ?? 0;
  const [error, setError] = useState<string>();
  const active = useRef(false);
  const working = useRef(false);
  useLayoutEffect(() => {
    active.current = true;
    setBrowserWebviewsSuspended(true, "incoming-prompt");
    return () => {
      active.current = false;
      setBrowserWebviewsSuspended(false, "incoming-prompt");
    };
  }, []);
  function checkOwner() {
    if (!active.current || !current(review))
      throw new Error("Reopen the link in the original Space.");
  }
  function selectTarget(value: string) {
    setTarget(value);
    setModels(undefined);
    setModel("");
    setError(undefined);
  }
  async function loadModels() {
    if (!chosen?.engine || working.current) return;
    working.current = true;
    setError(undefined);
    setBusy("models");
    try {
      checkOwner();
      const rows = await listPrivateDraftModels(chosen, checkOwner);
      checkOwner();
      setModels(rows);
    } catch {
      if (active.current && current(review))
        setError("Couldn’t check the local CLI. Try again or keep the agent’s current model.");
      else closePromptReview(review);
    } finally {
      working.current = false;
      if (active.current) setBusy(undefined);
    }
  }
  async function saveLocal() {
    if (working.current || !text.trim()) return;
    working.current = true;
    setError(undefined);
    setBusy("saving");
    try {
      checkOwner();
      await saveAndShowLocalDraft(review, text, checkOwner);
      closePromptReview(review);
    } catch (cause) {
      if (active.current && current(review))
        setError(cause instanceof Error ? cause.message : "Couldn’t save this draft.");
    } finally {
      working.current = false;
      if (active.current) setBusy(undefined);
    }
  }
  async function act(create: boolean) {
    if (working.current || !text.trim()) return;
    working.current = true;
    setError(undefined);
    setBusy(create ? "creating" : "loading");
    try {
      checkOwner();
      if (create) {
        if (!chosen) return;
        if (model) {
          if (!models?.some((entry) => entry.id === model)) return;
          await createLinkedPromptDraft(chosen, text, checkOwner, model);
        } else await createLinkedPromptDraft(chosen, text, checkOwner);
        closePromptReview(review);
      } else {
        const channels = repository
          ? await listPrivateDraftChannels(review.spaceId, repository)
          : await listPrivateDraftChannels(review.spaceId);
        checkOwner();
        selectTarget("");
        setOptions(channels);
      }
    } catch {
      if (!active.current || !current(review)) {
        closePromptReview(review);
        return;
      }
      selectTarget("");
      setOptions(undefined);
      setError(
        create
          ? "Couldn’t open the draft. Check for an empty thread before retrying. Your prompt was not sent."
          : "Couldn’t load your private agents. Check your connection and try again.",
      );
    } finally {
      working.current = false;
      if (active.current) setBusy(undefined);
    }
  }
  return (
    <PromptLinkReview
      spaceName={spaceName}
      reference={link.kind === "new" ? link.repository?.url : pr}
      suggestion={
        link.kind === "new" ? [link.provider, link.model].filter(Boolean).join(" / ") : undefined
      }
      removed={link.prompt?.hiddenCharacters ?? 0}
      options={options?.map(({ channelId, label, matchedRepository }) => ({
        value: channelId,
        label: matchedRepository ? "Matches repo / " + label : label,
      }))}
      matchNotice={
        repository && options?.length
          ? chosen
            ? chosen.matchedRepository
              ? "This agent’s project matches the linked repository."
              : "This agent has no verified match for the linked repository. Check its project before continuing."
            : matching
              ? "Private agents in matching projects appear first."
              : "No matching private agent was verified in this Space. Choose manually or save just the text."
          : undefined
      }
      modelPicker={
        chosen?.engine
          ? {
              loading: busy === "models",
              value: model,
              options: models?.map((item) => ({
                value: item.id,
                label: item.id === requested ? item.label + " (suggested)" : item.label,
              })),
              alternative: !!(
                link.kind === "new" &&
                (link.model || link.provider) &&
                ((provider && provider !== chosen.engine) ||
                  (models && link.model && !models.some((item) => item.id === requested)))
              ),
              onLoad: () => void loadModels(),
              onSelect: setModel,
            }
          : undefined
      }
      text={text}
      target={target}
      error={error}
      loading={busy === "loading"}
      creating={busy === "creating"}
      saving={busy === "saving"}
      onSave={() => void saveLocal()}
      onChange={setText}
      onSelect={selectTarget}
      onLoad={() => void act(false)}
      onCreate={() => void act(true)}
      onClose={() => closePromptReview(review)}
    />
  );
}
