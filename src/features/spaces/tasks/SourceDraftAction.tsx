import { FilePenLine } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { Button, IconButton, Text, notify } from "@misty/ui";
import type { ForgePullRequest } from "@/features/agents/project_repository";
import { useSourceControl } from "@/features/settings/source_control";
import { readWriters, writerKey } from "./source_writers";
import { reviewGuideKey, type useReviewNotebook } from "./use_review_notebook";
import { ReviewAgentDraft } from "./ReviewAgentDraft";
import { canGuide, draftTitles, sourcePrompt, type DraftContext } from "./source_drafts";
import { readInstructions, useInstructionScope } from "./source_instructions";

type DraftProps = { spaceId: string; context: DraftContext; disabled?: boolean; onOpened?(): void };
export function SourceDraftAction(props: DraftProps) {
  const scope = useInstructionScope();
  return (
    <ScopedAction
      key={JSON.stringify([scope, props.spaceId, props.context])}
      scope={scope}
      {...props}
    />
  );
}
function ScopedAction({
  scope,
  spaceId,
  context,
  disabled,
  onOpened,
}: DraftProps & { scope?: string }) {
  const settings = useSourceControl();
  const [draft, setDraft] = useState<{ text: string; preferred?: string; unknown: boolean }>();
  const [pending, setPending] = useState(false);
  const request = useRef<symbol | null>(null);
  const title = draftTitles[context.kind];
  const mounted = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      request.current = null;
    };
  }, []);
  const open = async () => {
    if (!scope || !spaceId || disabled || request.current) return;
    const token = Symbol();
    request.current = token;
    setPending(true);
    try {
      const instructions =
        context.kind === "guide"
          ? await readInstructions(scope, "guide")
          : settings.style === "custom"
            ? await readInstructions(scope, "writing")
            : "";
      if (token !== request.current) return;
      if (context.kind !== "guide" && settings.style === "custom" && !instructions) {
        notify({
          message: "Save your writing instructions in Settings under Git first.",
          tone: "error",
        });
        return;
      }
      const defaults = await readWriters(writerKey(scope, spaceId)).catch(() => undefined);
      if (token !== request.current) return;
      setDraft({
        text: sourcePrompt(context, settings, instructions),
        preferred: context.kind === "guide" ? defaults?.guide : defaults?.writer,
        unknown: !defaults,
      });
    } catch {
      if (token === request.current)
        notify({
          message: "Couldn’t prepare the private draft. Check your Git settings and try again.",
          tone: "error",
        });
    } finally {
      if (token === request.current) {
        request.current = null;
        setPending(false);
      }
    }
  };
  const action = {
    disabled: disabled || !spaceId || !scope || pending,
    onClick: () => void open(),
  };
  return (
    <>
      {context.kind === "commit" ? (
        <IconButton label={title} {...action}>
          <FilePenLine />
        </IconButton>
      ) : (
        <Button variant="secondary" {...action}>
          {title}
        </Button>
      )}
      {draft && (
        <ReviewAgentDraft
          spaceId={spaceId}
          title={title}
          prompt={draft.text}
          defaultTarget={draft.unknown ? "unavailable" : draft.preferred}
          checkOwner={() => {
            if (!mounted.current) throw Error("Reopen this draft in the original profile.");
          }}
          onOpened={onOpened}
          onClose={() => setDraft(undefined)}
        />
      )}
    </>
  );
}

export function ReviewGuide({
  pr,
  spaceId,
  startTour,
  notebook,
}: {
  pr: ForgePullRequest;
  spaceId?: string;
  startTour?(): void;
  notebook?: ReturnType<typeof useReviewNotebook>;
}) {
  const context = { kind: "guide", number: pr.number, sha: pr.headSha ?? pr.ciHeadSha } as const;
  return (
    <div className="flex min-h-0 flex-col items-start gap-3 overflow-y-auto p-4">
      <Text size="control" weight="medium">
        Review guide for #{pr.number}
      </Text>
      <Text size="control" tone="muted" wrap>
        Walk through the changed files using J and K. To add explanations, review and send a draft
        to a private agent thread, then paste the reply under Use agent guide in the tour.
      </Text>
      {startTour && notebook?.guides && (
        <Button
          variant="primary"
          onClick={() => {
            notebook.requestTour(reviewGuideKey(pr));
            startTour();
          }}
        >
          Start guided tour
        </Button>
      )}
      {spaceId && canGuide(context) ? (
        <SourceDraftAction spaceId={spaceId} context={context} />
      ) : (
        <Text size="meta" tone="muted" wrap>
          {spaceId
            ? "This review needs a verified head commit. Refresh the pull request to check again."
            : "Open the repository in its Space to choose an agent."}
        </Text>
      )}
    </div>
  );
}
