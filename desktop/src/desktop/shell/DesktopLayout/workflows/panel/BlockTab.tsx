import { useEffect, useMemo, useState } from "react";
import {
  Badge,
  Button,
  DisclosureButton,
  EmptyState,
  Field,
  Input,
  PaneLoading,
  Text,
} from "@misty-ui/desktop";
import { isTrigger, type Block } from "@misty/workflows";
import { BlockIcon } from "@/desktop/shell/DesktopLayout/workflows/BlockIcon";
import { FormFields } from "@/desktop/shell/DesktopLayout/workflows/fields/FormFields";
import {
  outputsOf,
  ReferencesContext,
  referencesFor,
} from "@/desktop/shell/DesktopLayout/workflows/fields/references";
import { StepDetails } from "@/desktop/shell/DesktopLayout/workflows/RunSteps";
import { useStep } from "@/desktop/shell/DesktopLayout/workflows/WorkflowBlockCard";
import {
  formOf,
  useEditor,
  useEditorState,
  useWorkflow,
} from "@/desktop/shell/DesktopLayout/workflows/workflowEditor";
import { changeBlock, renameBlock } from "@/desktop/shell/DesktopLayout/workflows/workflowGraph";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";

/** The settings of the block that is selected. */
export function BlockTab() {
  const workflow = useWorkflow();
  const selected = useEditorState((state) => state.selected);
  const block = selected.length === 1 ? workflow.blocks[selected[0]!] : undefined;
  if (!block)
    return (
      <EmptyState
        title={selected.length ? `${selected.length} blocks selected` : "Select a block"}
      />
    );
  return <BlockForm key={block.id} block={block} />;
}

function NameField({ block, disabled }: { block: Block; disabled: boolean }) {
  const editor = useEditor();
  const [name, setName] = useState(block.name);
  useEffect(() => setName(block.name), [block.name]);
  const keep = () => {
    const next = name.trim();
    if (!next || next === block.name) setName(block.name);
    else editor.change((workflow) => renameBlock(workflow, block.id, next));
  };
  return (
    <Input
      aria-label="Name of the block"
      value={name}
      disabled={disabled}
      onChange={(event) => setName(event.target.value)}
      onBlur={keep}
      onKeyDown={(event) => {
        if (event.key === "Enter") event.currentTarget.blur();
      }}
    />
  );
}

function BlockForm({ block }: { block: Block }) {
  const editor = useEditor();
  const workflow = useWorkflow();
  const forms = useEditorState((state) => state.forms);
  const secrets = useList("secrets").items;
  const step = useStep(block.id);
  const form = formOf(block.type, forms);
  const disabled = workflow.locked || Boolean(block.locked);
  const references = useMemo(
    () => referencesFor(workflow, block.id, forms, secrets ?? []),
    [workflow, block.id, forms, secrets],
  );
  const outputs = Object.entries(outputsOf(workflow, block, form));
  if (!form) return <PaneLoading label="Opening the block" />;
  const set = (id: string, value: unknown) =>
    editor.change((now) => {
      const values = { ...now.blocks[block.id]!.values, [id]: value };
      return changeBlock(now, block.id, { values });
    }, `${block.id}.${id}`);
  return (
    <ReferencesContext.Provider value={references}>
      <div className="misty-scrollbar-rounded flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-3">
        <div className="flex items-center gap-2">
          <BlockIcon type={block.type} />
          <div className="min-w-0 flex-1">
            <NameField block={block} disabled={disabled} />
          </div>
          {block.locked ? <Badge>Locked</Badge> : null}
        </div>
        <FormFields
          type={block.type}
          fields={form.fields}
          values={block.values}
          variables={workflow.variables}
          workflowId={workflow.id}
          disabled={disabled}
          onChange={set}
        />
        {isTrigger(block.type) || block.type === "note" ? null : (
          <RetryFields block={block} disabled={disabled} />
        )}
        {outputs.length ? (
          <section aria-label="Outputs" className="flex flex-col gap-1.5 border-t pt-3">
            <Text size="control">Outputs</Text>
            {outputs.map(([name, output]) => (
              <div key={name} className="flex items-baseline gap-3">
                <Text size="meta" className="shrink-0">
                  {name}
                </Text>
                <Text size="meta" tone="muted" className="min-w-0 flex-1 text-right">
                  {output.description ?? output.type ?? ""}
                </Text>
              </div>
            ))}
          </section>
        ) : null}
        {step ? (
          <section aria-label="Last run" className="flex flex-col gap-3 border-t pt-3">
            <Text size="control">Last run</Text>
            <StepDetails step={step} />
          </section>
        ) : null}
      </div>
    </ReferencesContext.Provider>
  );
}

function RetryFields({ block, disabled }: { block: Block; disabled: boolean }) {
  const editor = useEditor();
  const [open, setOpen] = useState(Boolean(block.retry));
  const { attempts = 0, delayMs = 1000 } = block.retry ?? {};
  const set = (retry: Block["retry"]) =>
    editor.change((workflow) => changeBlock(workflow, block.id, { retry }), `${block.id}.retry`);
  return (
    <>
      <div>
        <DisclosureButton open={open} onClick={() => setOpen(!open)}>
          If it fails
        </DisclosureButton>
      </div>
      {open ? (
        <div className="grid grid-cols-2 gap-2">
          <Field label="Try again">
            <Input
              type="number"
              min={0}
              max={10}
              disabled={disabled}
              value={attempts}
              onChange={(event) =>
                set({ attempts: Math.min(10, Math.max(0, Number(event.target.value))), delayMs })
              }
            />
          </Field>
          <Field label="Seconds between">
            <Input
              type="number"
              min={0}
              disabled={disabled}
              value={delayMs / 1000}
              onChange={(event) =>
                set({ attempts, delayMs: Math.max(0, Number(event.target.value)) * 1000 })
              }
            />
          </Field>
          {block.retry && !disabled ? (
            <div>
              <Button variant="quiet" onClick={() => set(undefined)}>
                Don’t try again
              </Button>
            </div>
          ) : null}
        </div>
      ) : null}
    </>
  );
}
