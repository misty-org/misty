// Adapted from Orca's task-page/github/issue-creation/IssueDialog and lib/keyboard/screen-submit-shortcut.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
// Issue templates follow T3 Code's IssueTemplateList (MIT © 2026 T3 Tools Inc.).
import { useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { Tag, X } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogContent,
  DialogHeader,
  DialogBody,
  DialogFooter,
  DialogTitle,
  DropdownMenu,
  DropdownMenuContent,
  MenuCheckItem,
  Field,
  FieldError,
  Input,
  Kbd,
  MenuTrigger,
  SidewaysScroll,
  Text,
  Textarea,
  notify,
} from "@misty/ui";
import { desktopOs } from "@/shared/platform/desktop_os";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import { IssueTemplatePicker } from "./IssueTemplatePicker";
import { issueTemplateSource, type IssueTemplate, type IssueTemplates } from "./issue_templates";
import { reviewThreadOwner } from "./inline_review_threads";
import { ForgeLabelBadge, ForgeMarkdown, formatForgeError } from "./ForgeVisuals";

export function issueSubmitShortcut(event: KeyboardEvent, eitherModifier = false) {
  if (
    event.defaultPrevented ||
    event.nativeEvent.isComposing ||
    event.nativeEvent.keyCode === 229 ||
    event.key !== "Enter" ||
    event.altKey ||
    event.shiftKey ||
    event.repeat
  )
    return false;
  if (eitherModifier) return event.metaKey || event.ctrlKey;
  return desktopOs() === "macos"
    ? event.metaKey && !event.ctrlKey
    : event.ctrlKey && !event.metaKey;
}

function labelList(value: string, literal: string[] = []) {
  const names = new Map<string, string>();
  for (const raw of [...value.split(","), ...literal]) {
    const name = raw.trim();
    if (name && !names.has(name.toLowerCase())) names.set(name.toLowerCase(), name);
  }
  return [...names.values()];
}

interface Props {
  checkout: string;
  repoLabel: string;
  webUrl: string | null;
  spaceId?: string;
  open: boolean;
  labels: Map<string, string | undefined>;
  onClose(): void;
  onCreated(): void;
}

function labelFields(labels: string[]) {
  return {
    labelText: labels.filter((l) => !l.includes(",")).join(", "),
    literal: labels.filter((l) => l.includes(",")),
  };
}

function initialDraft(template?: IssueTemplate) {
  return {
    title: template?.title ?? "",
    body: template?.body ?? "",
    ...labelFields(template?.labels ?? []),
    assigneeText: template?.assignees.join(", ") ?? "",
  };
}

export function IssueDialog(props: Props) {
  const key = JSON.stringify([reviewThreadOwner(), props.checkout, props.webUrl, props.spaceId]);
  return <IssueDraft key={key} {...props} />;
}

function IssueDraft({
  checkout,
  repoLabel,
  webUrl,
  spaceId,
  open,
  labels,
  onClose,
  onCreated,
}: Props) {
  const github = !!webUrl && /github\.com/i.test(webUrl);
  const [page, setPage] = useState<IssueTemplates>();
  const [templateKey, setTemplateKey] = useState<string>();
  const [failed, setFailed] = useState("");
  const [request, reload] = useState(0);
  const [draft, setDraft] = useState(initialDraft());
  const { title, body, labelText, literal, assigneeText } = draft;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [mode, setMode] = useState<"write" | "preview">("write");
  const source = useRef<ReturnType<typeof issueTemplateSource> | undefined>(undefined);
  const owner = useRef<symbol | undefined>(undefined);
  const lastRevision = useRef<string | undefined>(undefined);
  const drafts = useRef(new Map<string, ReturnType<typeof initialDraft>>());
  const posting = useRef(false);
  const close = useRef(onClose);
  useLayoutEffect(() => {
    close.current = onClose;
  });
  useLayoutEffect(() => {
    if (!open) return;
    const token = Symbol();
    owner.current = token;
    setPage(undefined);
    setError("");
    setFailed("");
    const invalidate = () => {
      if (owner.current !== token) return;
      owner.current = undefined;
      posting.current = false;
      source.current = undefined;
      drafts.current.clear();
      lastRevision.current = undefined;
      setDraft(initialDraft());
      setTemplateKey(undefined);
      setPage(undefined);
      setBusy(false);
      close.current();
    };
    let detach: (() => void) | undefined;
    if (github && webUrl) {
      const failure = (cause: unknown) => {
        if (owner.current !== token) return;
        if (source.current && !source.current.current()) return invalidate();
        setFailed(formatForgeError(cause, "Couldn’t verify GitHub issue templates."));
      };
      try {
        const next = issueTemplateSource(checkout, webUrl, spaceId);
        source.current = next;
        detach = next.onInvalidate(invalidate);
        void next
          .read()
          .then((result) => {
            if (owner.current !== token) return;
            if (!next.current()) return invalidate();
            if (lastRevision.current && lastRevision.current !== result.revision) {
              drafts.current.clear();
              setDraft(initialDraft());
              setTemplateKey(undefined);
              setMode("write");
              setError(
                "The GitHub account or templates changed. Review the new draft before posting.",
              );
            }
            lastRevision.current = result.revision;
            setPage(result);
          })
          .catch(failure);
      } catch (cause) {
        failure(cause);
      }
    }
    return () => {
      detach?.();
      if (owner.current === token) {
        owner.current = undefined;
        source.current = undefined;
        posting.current = false;
      }
    };
  }, [checkout, github, webUrl, spaceId, open, request]);

  const template = page?.templates.find((t) => t.key === templateKey);
  const ready = !github || (!!page && (!!template || (!templateKey && page.blankIssuesEnabled)));
  const pick = (next?: IssueTemplate) => {
    if (!source.current?.current() || posting.current) return;
    drafts.current.set(templateKey ?? "", draft);
    setTemplateKey(next?.key);
    setDraft(drafts.current.get(next?.key ?? "") ?? initialDraft(next));
    setError("");
    setMode("write");
  };
  const selected = labelList(labelText, literal);
  const submit = async () => {
    const token = owner.current;
    const active = source.current;
    if (!open || !token || !ready || !title.trim() || busy || posting.current) return;
    if (github && (!active?.current() || !page)) return;
    posting.current = true;
    setBusy(true);
    setError("");
    try {
      let metadataApplied = true;
      if (github) {
        if (!active || !page) return;
        const created = await active.create({
          revision: page.revision,
          templateKey: templateKey ?? null,
          title: title.trim(),
          body: body.trim(),
          labels: selected,
          assignees: labelList(assigneeText),
        });
        metadataApplied = created.metadataApplied;
      } else await repositoryForgeAPI.createIssue(checkout, title.trim(), body.trim(), selected);
      if (token !== owner.current || (active && !active.current())) return;
      drafts.current.clear();
      setDraft(initialDraft());
      setTemplateKey(undefined);
      setMode("write");
      notify({
        message: metadataApplied
          ? "Issue created."
          : "Issue created. GitHub didn’t apply all labels or assignees.",
      });
      onClose();
      onCreated();
    } catch (cause) {
      if (token === owner.current && (!active || active.current()))
        setError(formatForgeError(cause, "Couldn't create issue."));
    } finally {
      if (token === owner.current) {
        posting.current = false;
        setBusy(false);
      }
    }
  };
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next && !busy) onClose();
      }}
    >
      <DialogContent
        layout="scroll"
        size="lg"
        onKeyDown={(event) => {
          if (issueSubmitShortcut(event)) {
            event.preventDefault();
            void submit();
          }
        }}
      >
        <DialogHeader>
          <DialogTitle>{repoLabel ? "New issue in " + repoLabel : "New issue"}</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-3">
          {github && (
            <IssueTemplatePicker
              page={page}
              selected={template}
              failed={failed}
              busy={busy}
              pick={pick}
              reload={() => reload((n) => n + 1)}
            />
          )}
          {ready && (
            <>
              <Field label="Title">
                <Input
                  autoFocus
                  placeholder="Issue title"
                  value={title}
                  disabled={busy}
                  onChange={(event) => setDraft({ ...draft, title: event.target.value })}
                  onKeyDown={(event) => {
                    if (
                      event.key === "Enter" &&
                      !event.repeat &&
                      !event.ctrlKey &&
                      !event.metaKey &&
                      !event.altKey &&
                      !event.shiftKey &&
                      !event.nativeEvent.isComposing &&
                      event.nativeEvent.keyCode !== 229
                    ) {
                      event.preventDefault();
                      void submit();
                    }
                  }}
                />
              </Field>
              <div className="flex min-w-0 items-center justify-between gap-2">
                <Text size="meta" weight="medium">
                  Description
                </Text>
                <ChoiceGroup<"write" | "preview">
                  size="sm"
                  label="Description mode"
                  value={mode}
                  onChange={setMode}
                  options={[
                    { value: "write", label: "Write" },
                    { value: "preview", label: "Preview" },
                  ]}
                />
              </div>
              {mode === "write" ? (
                <Textarea
                  aria-label="Description"
                  rows={5}
                  placeholder="Describe the issue…"
                  value={body}
                  disabled={busy}
                  onChange={(event) => setDraft({ ...draft, body: event.target.value })}
                />
              ) : body.trim() ? (
                <ForgeMarkdown text={body} />
              ) : (
                <Text tone="muted">Nothing to preview.</Text>
              )}
              <div className="flex min-w-0 items-end gap-2">
                <Field className="min-w-0 flex-1" label="Labels (comma-separated, optional)">
                  <Input
                    placeholder="bug, enhancement"
                    value={labelText}
                    disabled={busy}
                    onChange={(event) => setDraft({ ...draft, labelText: event.target.value })}
                  />
                </Field>
                {labels.size > 0 && (
                  <DropdownMenu>
                    <MenuTrigger label="Choose labels" icon={Tag} iconOnly disabled={busy} />
                    <DropdownMenuContent align="end">
                      {[...labels]
                        .sort(([a], [b]) => a.localeCompare(b))
                        .map(([label, color]) => {
                          const without = selected.filter(
                            (name) => name.toLowerCase() !== label.toLowerCase(),
                          );
                          return (
                            <MenuCheckItem
                              key={label}
                              checked={without.length !== selected.length}
                              onCheckedChange={(checked) =>
                                setDraft({
                                  ...draft,
                                  ...labelFields(checked ? [...without, label] : without),
                                })
                              }
                              label={<ForgeLabelBadge name={label} color={color} />}
                            />
                          );
                        })}
                    </DropdownMenuContent>
                  </DropdownMenu>
                )}
              </div>
              {literal.length > 0 && (
                <SidewaysScroll fade className="flex min-w-0 items-center gap-1">
                  {literal.map((name) => (
                    <Button
                      key={name}
                      size="sm"
                      variant="quiet"
                      disabled={busy}
                      iconEnd={X}
                      aria-label={"Remove label " + name}
                      onClick={() =>
                        setDraft({ ...draft, literal: literal.filter((l) => l !== name) })
                      }
                    >
                      {name}
                    </Button>
                  ))}
                </SidewaysScroll>
              )}
              {github && (
                <Field label="Assignees (comma-separated, optional)">
                  <Input
                    value={assigneeText}
                    disabled={busy}
                    placeholder="GitHub usernames"
                    onChange={(event) => setDraft({ ...draft, assigneeText: event.target.value })}
                  />
                </Field>
              )}
            </>
          )}
          {error && <FieldError message={error} />}
        </DialogBody>
        <DialogFooter start={<Kbd>{desktopOs() === "macos" ? "⌘↵" : "Ctrl+Enter"}</Kbd>}>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={busy || !ready || !title.trim()}
            onClick={() => void submit()}
          >
            Create issue
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
