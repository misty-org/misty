import { useState } from "react";
import { Boxes } from "lucide-react";
import {
  Badge,
  Button,
  Checkbox,
  EmptyState,
  ErrorState,
  ListRow,
  OptionSelect,
  PaneLoading,
  RowGroup,
  SectionHeading,
  Text,
} from "@misty-ui/desktop";
import type {
  ImportSummary,
  SetupItem,
  SetupKind,
  SetupPreview,
  SetupResult,
} from "@api/native/sessionImport";
import { importSummaryText } from "./undoImport";

const KINDS: readonly { kind: SetupKind; title: string }[] = [
  { kind: "skill", title: "Skills" },
  { kind: "instructions", title: "Instructions" },
  { kind: "mcp", title: "MCP servers" },
];

const oneLine = (text: string) => text.replace(/\s+/g, " ").trim().slice(0, 200);

/** The skills, instructions and MCP addresses other agent tools have, to pick from. */
export function ImportSetupList(props: {
  preview: SetupPreview | null;
  loading: boolean;
  error: string | null;
  selected: ReadonlySet<string>;
  onToggle: (item: SetupItem) => void;
  onTarget: (target: string) => void;
  onRetry: () => void;
}) {
  const [reading, setReading] = useState<string | null>(null);
  const { preview } = props;
  if (props.error) {
    return (
      <ErrorState
        inline
        title="Couldn't look at other agent tools"
        line={props.error}
        action={{ label: "Try again", onClick: props.onRetry }}
      />
    );
  }
  if (!preview || props.loading) return <PaneLoading label="Other agent tools" inline />;
  return (
    <>
      {preview.targets.length > 0 && preview.target ? (
        <div className="flex items-center justify-between gap-2">
          <Text size="meta" tone="muted">
            Add instructions and MCP servers to
          </Text>
          <div className="w-44">
            <OptionSelect
              aria-label="Agent to add to"
              value={preview.target}
              options={preview.targets.map(({ id, name }) => ({ value: id, label: name }))}
              onValueChange={props.onTarget}
            />
          </div>
        </div>
      ) : null}
      {preview.warnings.map((warning) => (
        <Text key={warning} size="caption" tone="muted" wrap>
          {warning}
        </Text>
      ))}
      {preview.items.length === 0 ? (
        <EmptyState inline icon={Boxes} title="Nothing found in other agent tools" />
      ) : null}
      {KINDS.map(({ kind, title }) => {
        const items = preview.items.filter((item) => item.kind === kind);
        if (!items.length) return null;
        return (
          <div key={kind} className="grid gap-1">
            <SectionHeading title={title} kind="label" />
            <RowGroup>
              {items.map((item) => {
                const ready = item.status === "ready";
                const line = [item.tool, item.note ?? oneLine(item.description)]
                  .filter(Boolean)
                  .join(", ");
                return (
                  <div key={item.id} className="grid gap-1">
                    <ListRow
                      label={item.name}
                      description={line}
                      disabled={!ready}
                      badge={
                        item.status === "already" ? (
                          <Badge variant="outline">Already there</Badge>
                        ) : item.status === "blocked" ? (
                          <Badge tone="amber">Can't be imported</Badge>
                        ) : undefined
                      }
                      onOpen={ready ? () => props.onToggle(item) : undefined}
                      trailing={
                        <div className="flex items-center gap-2">
                          {item.description ? (
                            <Button
                              type="button"
                              size="sm"
                              variant="quiet"
                              onClick={(event) => {
                                event.stopPropagation();
                                setReading(reading === item.id ? null : item.id);
                              }}
                            >
                              {reading === item.id ? "Hide" : "Show"}
                            </Button>
                          ) : null}
                          {ready ? (
                            <Checkbox
                              aria-label={`Select ${item.name}`}
                              checked={props.selected.has(item.id)}
                              onClick={(event) => event.stopPropagation()}
                              onCheckedChange={() => props.onToggle(item)}
                            />
                          ) : null}
                        </div>
                      }
                    />
                    {reading === item.id ? (
                      <Text
                        size="meta"
                        tone="muted"
                        wrap
                        className="whitespace-pre-wrap break-words px-3 pb-2"
                      >
                        {item.description}
                      </Text>
                    ) : null}
                  </div>
                );
              })}
            </RowGroup>
          </div>
        );
      })}
    </>
  );
}

/** What will be added besides chats, and where it goes. */
export function ImportSetupConfirm(props: { items: readonly SetupItem[]; targetName: string }) {
  if (!props.items.length) return null;
  return (
    <>
      <RowGroup>
        {props.items.map((item) => (
          <ListRow
            key={item.id}
            label={item.name}
            description={
              item.kind === "skill"
                ? `From ${item.tool}, for every agent in Misty`
                : `From ${item.tool}, to ${props.targetName}`
            }
          />
        ))}
      </RowGroup>
      <Text size="meta" tone="muted" wrap>
        Keys, tokens and passwords stay behind. Nothing that is already there is replaced.
      </Text>
    </>
  );
}

export function ImportSetupResults({ results }: { results: readonly SetupResult[] }) {
  if (!results.length) return null;
  return (
    <RowGroup>
      {results.map((result) => (
        <ListRow
          key={result.id}
          label={result.name}
          description={
            result.ok
              ? KINDS.find(({ kind }) => kind === result.kind)?.title
              : (result.error ?? "Import failed")
          }
          badge={result.ok ? <Badge tone="blue">Imported</Badge> : <Badge tone="red">Failed</Badge>}
        />
      ))}
    </RowGroup>
  );
}

/** Imports that can still be taken back. */
export function EarlierImports(props: {
  imports: readonly ImportSummary[];
  undoing: string | null;
  onUndo: (id: string) => void;
}) {
  if (!props.imports.length) return null;
  return (
    <div className="grid gap-1">
      <SectionHeading title="Earlier imports" kind="label" />
      <RowGroup>
        {props.imports.map((summary) => (
          <ListRow
            key={summary.id}
            label={importSummaryText(summary)}
            state={{ kind: "time", at: summary.at }}
            trailing={
              <Button
                type="button"
                size="sm"
                variant="quiet"
                disabled={props.undoing !== null}
                onClick={() => props.onUndo(summary.id)}
              >
                Undo import
              </Button>
            }
          />
        ))}
      </RowGroup>
    </div>
  );
}
