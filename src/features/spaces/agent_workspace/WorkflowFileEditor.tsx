// Adapted from T3 Code WorkflowDefinitionEditor.tsx at 3230a8a3. MIT, see NOTICE.
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ToolSuspense, WorkflowDefinitions, useConfirmDelete } from "@misty/ui";
import { WorkspaceSourcePreview } from "@/features/agents/project_repository";
import {
  setBrowserWebviewsSuspended,
  setWorkspaceFileDirty,
  useWorkspaceViewId,
  useWorkspaceViewShown,
} from "@/features/app-windows";
import type { WorkflowTemplate } from "./hub_automation";
import {
  workflowFiles,
  workflowOwner,
  type SavedModule,
  type ReviewedWorkflow,
} from "./workflow_files";
import { diskChange, isSaveChord, staleAfterSave } from "./workflow_definition_logic";
import { analyzeModule, MAX_WORKFLOW_BYTES, moduleName, workflowSource } from "./workflow_module";

type Draft = {
  name: string;
  text: string;
  baseline: SavedModule | null;
  stale?: SavedModule | null;
  sequence: number;
};

const normalized = (text: string) => text.replace(/\r\n?/g, "\n");
const dirty = (draft: Draft) =>
  !draft.baseline || normalized(draft.text) !== normalized(draft.baseline.source);
const changed = (draft: Draft, file: SavedModule | null): Draft => {
  if (!draft.baseline) return draft;
  if (!file) return { ...draft, stale: null };
  const change = diskChange({
    source: file.source,
    baseline: draft.baseline.source,
    dirty: dirty(draft),
    saving: null,
  });
  if (change === "follow") return { ...draft, text: file.source, baseline: file, stale: undefined };
  if (change === "stale")
    return draft.stale?.revision === file.revision ? draft : { ...draft, stale: file };
  if (draft.stale !== undefined) return { ...draft, stale: undefined };
  return draft;
};

export default function WorkflowFileEditor({
  account,
  spaceId,
  initial,
  seed,
  parameterizedSource,
  onClose,
  onUse,
}: {
  account: string;
  spaceId: string;
  initial?: string;
  seed: WorkflowTemplate;
  parameterizedSource?: string;
  onClose: () => void;
  onUse: (workflow: ReviewedWorkflow) => void;
}) {
  const [owner] = useState(() => workflowOwner(account, spaceId));
  const [draft, setDraft] = useState<Draft>();
  const [names, setNames] = useState<string[]>([]);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const [docId] = useState(() => "workflow:" + crypto.randomUUID());
  const { confirm, dialog } = useConfirmDelete();
  const view = useWorkspaceViewId();
  const shown = useWorkspaceViewShown();
  const alive = useRef(false);
  const sequence = useRef(0);
  const pending = useRef(false);
  const refreshId = useRef(0);
  const reading = useRef(false);
  const name = draft?.baseline ? draft.name : undefined;
  const hasChanges = !!draft && dirty(draft);
  const currentName = moduleName(draft?.name ?? "");
  const text = draft?.text;
  const report = useMemo(
    () => (text === undefined ? undefined : analyzeModule(currentName ?? "workflow.ts", text)),
    [text, currentName],
  );
  const namingIssue =
    !draft || draft.baseline
      ? undefined
      : !currentName
        ? { message: "Name the file using letters, digits, dots, dashes or underscores." }
        : names.includes(currentName)
          ? { message: "That file already exists. Choose a new name." }
          : undefined;
  const issue = namingIssue ?? report?.issue;
  useLayoutEffect(() => {
    alive.current = true;
    refreshId.current++;
    reading.current = false;
    return () => {
      alive.current = false;
    };
  }, []);
  useLayoutEffect(() => {
    if (!shown) return;
    setBrowserWebviewsSuspended(true, docId);
    return () => {
      setBrowserWebviewsSuspended(false, docId);
    };
  }, [docId, shown]);
  useLayoutEffect(() => {
    setWorkspaceFileDirty(docId, view ?? docId, hasChanges);
    return () => setWorkspaceFileDirty(docId, view ?? docId, false);
  }, [docId, view, hasChanges]);

  const refresh = useCallback(
    async (manual = false) => {
      if (pending.current || !alive.current || (!manual && reading.current)) return;
      const ticket = ++refreshId.current;
      reading.current = true;
      try {
        const [files, file] = await Promise.all([
          workflowFiles.list(owner),
          name ? workflowFiles.read(owner, name) : null,
        ]);
        if (!alive.current || ticket !== refreshId.current) return;
        setNames(files);
        if (name) setDraft((prev) => (prev?.name === name ? changed(prev, file) : prev));
        if (manual) {
          setError("");
          setStatus("");
        }
      } catch {
        if (alive.current && ticket === refreshId.current)
          setError("Couldn’t refresh definitions. Your draft is still open.");
      } finally {
        if (ticket === refreshId.current) reading.current = false;
      }
    },
    [owner, name],
  );

  const perform = useCallback(
    async (operation: () => Promise<void>) => {
      if (pending.current || !alive.current) return;
      pending.current = true;
      refreshId.current++;
      reading.current = false;
      setBusy(true);
      setError("");
      setStatus("");
      try {
        await operation();
      } catch (cause) {
        if (alive.current)
          setError(
            typeof cause === "string"
              ? cause
              : cause instanceof Error
                ? cause.message
                : "Couldn’t update this file.",
          );
      } finally {
        pending.current = false;
        if (alive.current) {
          setBusy(false);
          void refresh();
        }
      }
    },
    [refresh],
  );

  const open = useCallback(
    async (fileName: string) => {
      const file = await workflowFiles.read(owner, fileName);
      if (!file) throw new Error("This file is no longer available.");
      if (alive.current)
        setDraft({
          name: fileName,
          text: file.source,
          baseline: file,
          sequence: ++sequence.current,
        });
    },
    [owner],
  );
  const opened = useRef(false);
  useEffect(() => {
    if (opened.current || !initial) return;
    opened.current = true;
    void perform(() => open(initial));
  }, [initial, open, perform]);
  useEffect(() => {
    if (!shown) return;
    const update = () => {
      if (document.visibilityState !== "hidden") void refresh();
    };
    update();
    window.addEventListener("focus", update);
    const id = window.setInterval(update, 4500);
    return () => {
      window.clearInterval(id);
      window.removeEventListener("focus", update);
    };
  }, [refresh, shown]);
  async function leave(next: () => void) {
    if (pending.current) return;
    if (
      hasChanges &&
      !(await confirm({
        title: "Discard this draft?",
        what: "Unsaved workflow edits will be lost.",
        confirmLabel: "Discard",
      }))
    )
      return;
    if (alive.current && !pending.current) {
      setError("");
      setStatus("");
      next();
    }
  }
  async function save(replace = false) {
    if (!draft || issue || !currentName || (!replace && (!hasChanges || draft.stale !== undefined)))
      return;
    const edited = draft.text;
    const expected = replace ? draft.stale : draft.baseline;
    await perform(async () => {
      const saved = await workflowFiles.save(
        owner,
        currentName,
        edited,
        expected?.revision ?? null,
      );
      if (!alive.current) return;
      setNames((names) => [...new Set([...names, currentName])].sort());
      setDraft((prev) =>
        prev?.sequence === draft.sequence
          ? {
              ...prev,
              name: currentName,
              baseline: saved,
              stale: staleAfterSave(prev.stale ?? null, draft.stale ?? null)
                ? prev.stale
                : undefined,
            }
          : prev,
      );
      setStatus("Saved on this computer.");
    });
  }
  async function replace() {
    if (!draft || draft.stale === undefined) return;
    if (
      draft.stale &&
      !(await confirm({
        title: "Replace the file on disk?",
        what: "Your draft replaces the other changes. This cannot be undone.",
        confirmLabel: "Replace",
      }))
    )
      return;
    if (alive.current) await save(true);
  }
  async function remove() {
    const expected = draft?.baseline?.revision;
    if (!name || !expected) return;
    await confirm({
      title: "Delete " + name + "?",
      what: "The local file and any unsaved edits will be lost. Existing runs keep their steps.",
      onConfirm: async () => {
        if (!alive.current) return;
        await workflowFiles.delete(owner, name, expected);
        if (alive.current) {
          setDraft(undefined);
          setStatus("");
          setError("");
          setNames((files) => files.filter((n) => n !== name));
        }
      },
    });
  }
  function createDraft(name: string, source: string) {
    if (!alive.current) return;
    setDraft({ name, text: source, baseline: null, sequence: ++sequence.current });
  }
  function newFile() {
    let index = 1;
    const base = seed.workflow_id === "custom" ? "workflow" : seed.workflow_id;
    let value = base + ".ts";
    while (names.includes(value)) value = base + "-" + ++index + ".ts";
    createDraft(value, parameterizedSource ?? workflowSource(seed, value.slice(0, -3)));
  }
  const stale = draft?.stale;
  // Run-specific values live only for the selected revision. Never splice
  // user input into source or carry it to a different definition.
  const [entry, setEntry] = useState<{ key: string; values: Map<string, string> }>();
  const inputKey = JSON.stringify([draft?.sequence, draft?.baseline?.revision]);
  const payload = report?.payload;
  const values = entry?.key === inputKey ? entry.values : new Map<string, string>();
  const result = payload?.resolve(values);
  const template = report?.template ?? result?.template;
  const count = template?.steps.length ?? payload?.stepCount;
  const input =
    payload && name && !hasChanges && stale === undefined
      ? {
          fields: payload.fields,
          values,
          error: result?.error,
          onChange: (field: string, value: string) =>
            setEntry((previous) => ({
              key: inputKey,
              values: new Map(previous?.key === inputKey ? previous.values : undefined).set(
                field,
                value,
              ),
            })),
        }
      : undefined;
  if (!shown) return null;
  return (
    <>
      <WorkflowDefinitions
        name={name}
        names={names}
        draftName={draft && !draft.baseline ? draft.name : undefined}
        busy={busy}
        dirty={hasChanges}
        status={hasChanges ? "Unsaved changes" : status}
        issue={issue}
        incompatible={report?.unsupported}
        error={error}
        stale={stale === undefined ? undefined : stale ? "changed" : "deleted"}
        input={input}
        summary={
          count && report?.version
            ? (template?.workflow_name ?? payload?.id) +
              ", version " +
              report.version +
              ", " +
              count +
              (count === 1 ? " step" : " steps")
            : undefined
        }
        onName={(value) => setDraft((old) => (old ? { ...old, name: value } : old))}
        onClose={() => void leave(onClose)}
        onSelect={(value) => void leave(() => void perform(() => open(value)))}
        onRefresh={() => void refresh(true)}
        onReveal={() =>
          void perform(async () => {
            await workflowFiles.reveal(owner);
          })
        }
        onNew={() => void leave(newFile)}
        onImport={(file) =>
          void leave(
            () =>
              void perform(async () => {
                if (file.size > MAX_WORKFLOW_BYTES)
                  throw new Error("Workflow files can be at most 512 KiB.");
                if (moduleName(file.name) !== file.name)
                  throw new Error("Choose a .ts, .js, .mts or .mjs file.");
                const content = new TextDecoder("utf-8", { fatal: true }).decode(
                  await file.arrayBuffer(),
                );
                createDraft(file.name, content);
              }),
          )
        }
        onDelete={() => void remove()}
        onReplace={() => void replace()}
        onReload={() =>
          void leave(() => {
            if (name && stale) void perform(() => open(name));
            else setDraft(undefined);
          })
        }
        onUse={() => {
          if (
            name &&
            draft?.baseline &&
            template &&
            report?.version &&
            stale === undefined &&
            !hasChanges
          )
            onUse({
              name,
              revision: draft.baseline.revision,
              template,
              parameterizedSource:
                payload ||
                template.steps.at(-1)?.output_join ||
                template.steps.at(-1)?.output_fields
                  ? draft.baseline.source
                  : undefined,
              version: report.version,
              owner,
            });
        }}
        onKeyDown={(event) => {
          if (
            event.nativeEvent.isComposing ||
            !isSaveChord(event.nativeEvent, navigator.platform.includes("Mac"))
          )
            return;
          event.preventDefault();
          event.stopPropagation();
          void save();
        }}
        editor={
          draft ? (
            <ToolSuspense label="Open definition" what="this workflow file">
              <WorkspaceSourcePreview
                key={draft.sequence}
                path={currentName ?? "workflow.ts"}
                content={{
                  text: draft.baseline?.source ?? "",
                  kind: "text",
                  size: draft.text.length,
                  mtimeMs: 0,
                  truncated: false,
                }}
                binding={{
                  privateBuffer: true,
                  text: draft.text,
                  saved: draft.baseline?.source ?? "",
                  saving: busy || !!issue || stale !== undefined || !hasChanges,
                  onChange: (value) =>
                    setDraft((old) =>
                      old?.sequence === draft.sequence ? { ...old, text: value } : old,
                    ),
                  onSave: () => save(),
                }}
              />
            </ToolSuspense>
          ) : null
        }
      />
      {dialog}
    </>
  );
}
