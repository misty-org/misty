import { useEffect, useState } from "react";
import { ChevronRight, Code, Plus, X } from "lucide-react";
import {
  Button,
  Collapsible,
  CollapsibleContent,
  IconButton,
  Input,
  OptionSelect,
  Pressable,
  SearchablePicker,
  Surface,
  Text,
} from "@misty-ui/desktop";
import type { BlockForm, ServiceInfo, ToolChoice } from "@misty/workflows";
import { BlockIcon } from "@/desktop/shell/DesktopLayout/workflows/BlockIcon";
import { newId } from "@/desktop/shell/DesktopLayout/workflows/workflowGraph";
import { serviceForm } from "@/desktop/shell/DesktopLayout/workflows/workflowHost";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { FormFields } from "./FormFields";
import { ReferenceText } from "./ReferenceText";

/** What an agent may use while it works: services, other workflows and code of the person's own. */
export function ToolsField({
  value,
  onChange,
  disabled,
  workflowId,
}: {
  value: unknown;
  onChange(value: ToolChoice[]): void;
  disabled?: boolean;
  workflowId: string;
}) {
  const tools = Array.isArray(value) ? (value as ToolChoice[]) : [];
  const services = useList("services").items ?? [];
  const workflows = (useList("overview").items?.workflows ?? []).filter(
    ({ id }) => id !== workflowId,
  );
  const [open, setOpen] = useState("");

  const add = (tool: ToolChoice) => {
    onChange([...tools, tool]);
    setOpen(tool.id);
  };
  const pick = (what: string) => {
    const [kind, id = ""] = what.split(/:(.*)/s);
    if (kind === "service") add({ id: newId(), kind, service: id, values: {} });
    else if (kind === "workflow") add({ id: newId(), kind, workflow: id });
    else
      add({
        id: newId(),
        kind: "code",
        name: "my_tool",
        description: "",
        schema: '{\n  "type": "object",\n  "properties": {}\n}',
        code: "return input;",
      });
  };
  const nameOf = (tool: ToolChoice) =>
    tool.kind === "service"
      ? (services.find((each) => each.type === tool.service)?.name ?? "Service")
      : tool.kind === "workflow"
        ? (workflows.find((each) => each.id === tool.workflow)?.name ?? "Workflow")
        : tool.name || "Code";

  return (
    <div className="flex flex-col gap-2">
      {tools.map((tool) => (
        <Surface key={tool.id} tone="faint" radius="md" className="flex flex-col gap-2 p-2">
          <div className="flex h-6 items-center gap-2">
            <Pressable
              className="flex min-w-0 flex-1 items-center gap-2 text-left"
              aria-expanded={open === tool.id}
              onClick={() => setOpen(open === tool.id ? "" : tool.id)}
            >
              <ChevronRight className={open === tool.id ? "rotate-90" : undefined} />
              <BlockIcon
                type={
                  tool.kind === "service"
                    ? (tool.service ?? "")
                    : tool.kind === "workflow"
                      ? "workflow"
                      : "function"
                }
              />
              <Text size="control">{nameOf(tool)}</Text>
            </Pressable>
            {disabled ? null : (
              <IconButton
                size="sm"
                label="Remove"
                onClick={() => onChange(tools.filter((each) => each.id !== tool.id))}
              >
                <X />
              </IconButton>
            )}
          </div>
          <Collapsible open={open === tool.id}>
            <CollapsibleContent>
              <ToolSettings
                tool={tool}
                disabled={disabled}
                onChange={(change) =>
                  onChange(
                    tools.map((each) => (each.id === tool.id ? { ...each, ...change } : each)),
                  )
                }
              />
            </CollapsibleContent>
          </Collapsible>
        </Surface>
      ))}
      <div>
        <SearchablePicker
          label="Add a tool"
          value=""
          searchLabel="Search tools"
          emptyLabel="No tools match"
          disabled={disabled}
          onPick={pick}
          trigger={
            <Button variant="quiet" icon={Plus} disabled={disabled}>
              Add a tool
            </Button>
          }
          options={[
            { value: "code", label: "Your own code", icon: Code },
            ...workflows.map((each) => ({
              value: `workflow:${each.id}`,
              label: each.name,
              detail: "Workflow",
            })),
            ...services.map((each: ServiceInfo) => ({
              value: `service:${each.type}`,
              label: each.name,
              keywords: [each.description],
            })),
          ]}
        />
      </div>
    </div>
  );
}

function ToolSettings({
  tool,
  onChange,
  disabled,
}: {
  tool: ToolChoice;
  onChange(change: Partial<ToolChoice>): void;
  disabled?: boolean;
}) {
  const [form, setForm] = useState<BlockForm | null>(null);
  const { service } = tool;
  useEffect(() => {
    if (!service) return;
    let live = true;
    void serviceForm(service)
      .then((found) => live && setForm(found))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [service]);

  if (tool.kind === "workflow")
    return (
      <ReferenceText
        aria-label="When to use it"
        lines={2}
        placeholder="When to use it"
        disabled={disabled}
        value={tool.description ?? ""}
        onChange={(description) => onChange({ description })}
      />
    );
  if (tool.kind === "code")
    return (
      <div className="flex flex-col gap-2">
        <Input
          aria-label="Name"
          placeholder="Name"
          disabled={disabled}
          value={tool.name ?? ""}
          onChange={(event) => onChange({ name: event.target.value.replace(/[^\w-]/g, "_") })}
        />
        <Input
          aria-label="What it does"
          placeholder="What it does"
          disabled={disabled}
          value={tool.description ?? ""}
          onChange={(event) => onChange({ description: event.target.value })}
        />
        <ReferenceText
          aria-label="Its input, as a JSON schema"
          code
          lines={5}
          disabled={disabled}
          value={tool.schema ?? ""}
          onChange={(schema) => onChange({ schema })}
        />
        <ReferenceText
          aria-label="Code"
          code
          lines={6}
          disabled={disabled}
          value={tool.code ?? ""}
          onChange={(code) => onChange({ code })}
        />
      </div>
    );
  if (!form || !service) return null;
  const actions = Object.entries(form.actions ?? {});
  const values = { ...tool.values, operation: tool.operation ?? "" };
  return (
    <div className="flex flex-col gap-3">
      {actions.length > 1 ? (
        <OptionSelect
          aria-label="What it may do"
          placeholder="What it may do"
          value={tool.operation ?? ""}
          disabled={disabled}
          options={actions.map(([id, action]) => ({ value: id, label: action.label }))}
          onValueChange={(operation) => onChange({ operation })}
        />
      ) : null}
      {tool.operation || actions.length < 2 ? (
        <>
          <Text size="meta" tone="muted" wrap>
            The agent fills in what you leave empty.
          </Text>
          <FormFields
            type={service}
            fields={form.fields.filter((field) => field.id !== "operation")}
            values={values}
            relaxed
            disabled={disabled}
            onChange={(id, next) => onChange({ values: { ...tool.values, [id]: next } })}
          />
        </>
      ) : null}
    </div>
  );
}
