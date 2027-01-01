import type { ReactNode } from "react";
import {
  Badge,
  Button,
  DialogBody,
  DialogFooter,
  ListRow,
  Progress,
  RowGroup,
  Text,
} from "@misty-ui/desktop";
import { cliEngineDisplayName, type ImportedSessionResult } from "@api/native/sessionImport";

export function SessionImportResultStep(props: {
  embedded?: boolean;
  importing: boolean;
  doneCount: number;
  totalCount: number;
  results: readonly ImportedSessionResult[];
  setup: ReactNode;
  setupCount: number;
  /** Takes back this whole import. Missing when it made nothing. */
  onUndo?: () => void;
  undoing: boolean;
  onOpenThread: (conversationId: string) => void;
  onClose: () => void;
}) {
  const successes = props.results.filter((item) => item.ok && item.conversationId);
  const failures = props.results.filter((item) => !item.ok);
  const progressPercent =
    props.totalCount > 0 ? Math.round((props.doneCount / props.totalCount) * 100) : 0;

  const body = (
    <>
      {props.importing ? (
        <div className="grid gap-2">
          <Progress value={progressPercent} />
          <Text size="meta" tone="muted">
            {props.doneCount} of {props.totalCount} processed
          </Text>
        </div>
      ) : (
        <Text size="meta" tone="muted" wrap>
          {successes.length > 0
            ? successes.length === 1
              ? "1 chat ready in Build."
              : `${successes.length} chats ready in Build.`
            : ""}
          {props.setupCount > 0
            ? ` ${props.setupCount === 1 ? "1 other thing" : `${props.setupCount} other things`} added.`
            : ""}
          {failures.length > 0 ? ` ${failures.length} could not be imported.` : ""}
        </Text>
      )}

      {props.results.length > 0 ? (
        <RowGroup>
          {props.results.map((result) => (
            <ListRow
              key={`${result.engine}:${result.sessionId}`}
              label={result.title || result.sessionId}
              description={
                result.ok
                  ? `${cliEngineDisplayName(result.engine)}, ${result.turnCount === 1 ? "1 turn" : `${result.turnCount} turns`}`
                  : (result.error ?? "Import failed")
              }
              badge={
                !result.ok ? (
                  <Badge tone="red">Failed</Badge>
                ) : result.alreadyExisted ? (
                  <Badge variant="outline">Already imported</Badge>
                ) : result.resumableNativeSession ? (
                  <Badge tone="green">Resumable</Badge>
                ) : (
                  <Badge tone="blue">Imported</Badge>
                )
              }
              onOpen={
                result.ok && result.conversationId
                  ? () => props.onOpenThread(result.conversationId!)
                  : undefined
              }
              trailing={
                result.ok && result.conversationId ? (
                  <Button
                    type="button"
                    size="sm"
                    variant="quiet"
                    onClick={(event) => {
                      event.stopPropagation();
                      props.onOpenThread(result.conversationId!);
                    }}
                  >
                    Open
                  </Button>
                ) : undefined
              }
            />
          ))}
        </RowGroup>
      ) : null}
      {props.setup}
    </>
  );

  if (props.embedded) {
    return <div className="grid gap-3 py-1">{body}</div>;
  }

  return (
    <>
      <DialogBody className="grid gap-3 py-1">{body}</DialogBody>

      <DialogFooter
        start={
          !props.importing && props.onUndo ? (
            <Button
              type="button"
              size="sm"
              variant="quiet"
              disabled={props.undoing}
              onClick={props.onUndo}
            >
              Undo import
            </Button>
          ) : undefined
        }
      >
        <Button
          type="button"
          size="md"
          variant="secondary"
          disabled={props.importing}
          onClick={props.onClose}
        >
          Done
        </Button>
        {!props.importing && successes[0]?.conversationId ? (
          <Button
            type="button"
            size="md"
            variant="primary"
            onClick={() => props.onOpenThread(successes[0]!.conversationId!)}
          >
            Open chat
          </Button>
        ) : null}
      </DialogFooter>
    </>
  );
}
