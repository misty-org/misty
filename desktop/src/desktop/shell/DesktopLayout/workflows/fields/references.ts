import { createContext } from "react";
import {
  coreBlock,
  inputsOf,
  isContainer,
  isTrigger,
  referenceName,
  type Block,
  type BlockForm,
  type InputField,
  type Output,
  type Workflow,
} from "@misty/workflows";
import { blocksBefore } from "@/desktop/shell/DesktopLayout/workflows/workflow_editor";

/** Something a text can point at: what an earlier block answered, a variable or a secret. */
export interface Reference {
  /** What goes into the text. */
  text: string;
  label: string;
  detail: string;
}

export const ReferencesContext = createContext<readonly Reference[]>([]);

const read = (text: unknown): Record<string, unknown> => {
  try {
    const value: unknown = typeof text === "string" ? JSON.parse(text) : text;
    return value && typeof value === "object" ? (value as Record<string, unknown>) : {};
  } catch {
    return {};
  }
};

/** What a block answers, by name. */
export function outputsOf(
  workflow: Workflow,
  block: Block,
  form: BlockForm | undefined,
): Record<string, Output> {
  if (isTrigger(block.type) || block.type === "approval") {
    const inputs = (block.values.inputs as InputField[] | undefined) ?? [];
    const named = block.type === "start" ? inputsOf(workflow) : inputs.filter((each) => each.name);
    return {
      ...Object.fromEntries(
        named.map((each) => [each.name, { type: each.type, description: each.description }]),
      ),
      ...form?.outputs,
    };
  }
  if (block.type === "agent") {
    const shape = read(block.values.format).properties;
    if (shape && typeof shape === "object" && Object.keys(shape).length)
      return shape as Record<string, Output>;
  }
  return form?.actions?.[String(block.values.operation ?? "")]?.outputs ?? form?.outputs ?? {};
}

export function referencesFor(
  workflow: Workflow,
  id: string,
  forms: Record<string, BlockForm>,
  secrets: readonly string[],
): Reference[] {
  const found: Reference[] = [];
  const before = blocksBefore(workflow, id);
  for (const block of before) {
    const inside = isContainer(block.type) && isWithin(workflow, id, block.id);
    if (inside) {
      found.push({
        text: `<${block.type}.index>`,
        label: `${block.type}.index`,
        detail: block.name,
      });
      found.push({
        text: `<${block.type}.currentItem>`,
        label: `${block.type}.currentItem`,
        detail: block.name,
      });
      continue;
    }
    const name = referenceName(block.name);
    const outputs = outputsOf(workflow, block, coreBlock(block.type) ?? forms[block.type]);
    for (const [key, output] of Object.entries(outputs))
      found.push({
        text: `<${name}.${key}>`,
        label: `${name}.${key}`,
        detail: output.description ?? output.type ?? "",
      });
    if (block.id !== id)
      found.push({
        text: `<${name}.error>`,
        label: `${name}.error`,
        detail: "Why it failed",
      });
  }
  for (const variable of workflow.variables)
    if (variable.name)
      found.push({
        text: `<variable.${referenceName(variable.name)}>`,
        label: `variable.${referenceName(variable.name)}`,
        detail: "Variable",
      });
  for (const secret of secrets)
    found.push({ text: `{{${secret}}}`, label: secret, detail: "Secret" });
  return found;
}

function isWithin(workflow: Workflow, id: string, container: string): boolean {
  for (let at = workflow.blocks[id]?.parentId; at; at = workflow.blocks[at]?.parentId)
    if (at === container) return true;
  return false;
}
