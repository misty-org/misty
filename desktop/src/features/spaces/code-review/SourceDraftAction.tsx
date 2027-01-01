import { FilePenLine, Footprints } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { Button, ButtonStack, IconButton, Text, notify } from "@misty-ui/desktop";
import { WORKFLOW_SKILL_MAP } from "@misty/agent-kit/composer/workflowSkills";
import type { ForgePullRequest } from "@features/agents/projectRepository";
import { useSourceControl } from "@features/settings/sourceControl";
import { reviewGuideKey, type useReviewNotebook } from "./useReviewNotebook";
import { WorkDraftDialog } from "@features/spaces/tasks/WorkDraftDialog";
import {
  canGuide,
  draftTitles,
  noInstructions,
  type DraftContext,
} from "@misty/core/git/sourceDrafts";
import { preparedPrompt, useInstructionScope } from "./sourceInstructions";

type DraftProps = {
  spaceId: string;
  checkout?: string;
  repoLabel?: string;
  branch?: string;
  context: DraftContext;
  disabled?: boolean;
  onOpened?(): void;
};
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
  checkout,
  repoLabel,
  branch,
  context,
  disabled,
  onOpened,
}: DraftProps & { scope?: string }) {
  const settings = useSourceControl();
  const [draft, setDraft] = useState<{ text: string }>();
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
      const text = await preparedPrompt(scope, settings, context);
      if (token === request.current) setDraft({ text });
    } catch (cause) {
      const unwritten = cause instanceof Error && cause.message === noInstructions;
      if (token === request.current)
        notify({
          message: unwritten
            ? noInstructions
            : "Couldn’t prepare the draft. Check your Git settings and try again.",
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
        <WorkDraftDialog
          spaceId={spaceId}
          checkout={checkout}
          repoLabel={repoLabel}
          branch={branch}
          title={title}
          prompt={draft.text}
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
  checkout,
  repoLabel,
  startTour,
  notebook,
}: {
  pr: ForgePullRequest;
  spaceId?: string;
  checkout?: string;
  repoLabel?: string;
  startTour?(): void;
  notebook?: ReturnType<typeof useReviewNotebook>;
}) {
  const context = { kind: "guide", number: pr.number, sha: pr.headSha ?? pr.ciHeadSha } as const;
  const [walkthroughPrompt, setWalkthroughPrompt] = useState<string | null>(null);
  return (
    <div className="flex min-h-0 flex-col items-start gap-3 overflow-y-auto p-4">
      <Text size="control" weight="medium">
        Guided walkthrough for #{pr.number}
      </Text>
      <Text size="control" tone="muted" wrap>
        Walk through the changed files using J and K, or have an agent generate and save a guided
        Walkthrough artifact directly to this Space&apos;s Library.
      </Text>
      <ButtonStack className="mx-0">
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
        {spaceId ? (
          <Button
            variant="secondary"
            icon={Footprints}
            onClick={() =>
              setWalkthroughPrompt(
                WORKFLOW_SKILL_MAP.walkthrough!.buildPrompt(
                  `Pull request #${pr.number}: ${pr.title}`,
                  {
                    spaceId,
                    folderPath: checkout,
                    branch: pr.headRef,
                  },
                ),
              )
            }
          >
            Write Walkthrough artifact
          </Button>
        ) : null}
        {spaceId && canGuide(context) ? (
          <SourceDraftAction
            spaceId={spaceId}
            checkout={checkout}
            repoLabel={repoLabel}
            branch={pr.headRef}
            context={context}
          />
        ) : null}
      </ButtonStack>
      {walkthroughPrompt && spaceId ? (
        <WorkDraftDialog
          spaceId={spaceId}
          checkout={checkout}
          repoLabel={repoLabel}
          branch={pr.headRef}
          title={`Guided walkthrough for #${pr.number}`}
          prompt={walkthroughPrompt}
          onClose={() => setWalkthroughPrompt(null)}
        />
      ) : null}
      {!spaceId || !canGuide(context) ? (
        <Text size="meta" tone="muted" wrap>
          {spaceId
            ? "This review needs a verified head commit. Refresh the pull request to check again."
            : "Open the repository in its Space to choose an agent."}
        </Text>
      ) : null}
    </div>
  );
}
