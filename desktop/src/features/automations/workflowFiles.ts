import { notify } from "@misty-ui/desktop";
import { isListener, type Block, type BlockForm, type Workflow } from "@misty/agent-kit/workflows";
import { formOf } from "./workflowEditor";
import { asWorkflow, emptyWorkflow } from "./workflowGraph";
import { askHost } from "./workflowHost";

/**
 * What of a block stays on this computer: the accounts it uses, which nobody else has, and keys
 * typed into a field instead of kept as a secret. `away` is for a file that leaves it: that has no folders of this
 * computer and nobody's names either.
 */
function keptBack(
  block: Block,
  forms: Record<string, BlockForm>,
  away = false,
): Record<string, unknown> {
  const fields = formOf(block.type, forms)?.fields ?? [];
  return Object.fromEntries(
    Object.entries(block.values).filter(([key, value]) => {
      const field = fields.find((each) => each.id === key);
      if (field?.type === "account") return true;
      if (
        away &&
        (field?.type === "folders" ||
          field?.type === "bot" ||
          (isListener(block.type) && key === "people"))
      )
        return true;
      return field?.password && value && !/^\s*\{\{\s*\w+\s*\}\}\s*$/.test(String(value));
    }),
  );
}

/** A workflow as text to keep, or with `away` to give to someone. */
export function workflowText(
  { name, description, blocks, edges, variables }: Workflow,
  forms: Record<string, BlockForm>,
  away = false,
): string {
  const open = Object.fromEntries(
    Object.entries(blocks).map(([id, block]) => {
      const back = keptBack(block, forms, away);
      const values = Object.fromEntries(
        Object.entries(block.values).filter(([key]) => !(key in back)),
      );
      return [id, { ...block, values }];
    }),
  );
  return JSON.stringify({ name, description, blocks: open, edges, variables }, null, 2);
}

/** Puts back what `workflowText` left out, in the blocks that are still there. */
export function withKept(
  next: Workflow,
  before: Workflow,
  forms: Record<string, BlockForm>,
): Workflow {
  const blocks = Object.fromEntries(
    Object.entries(next.blocks).map(([id, block]) => {
      const old = before.blocks[id];
      if (!old || old.type !== block.type) return [id, block];
      return [id, { ...block, values: { ...keptBack(old, forms), ...block.values } }];
    }),
  );
  return { ...next, blocks };
}

/** Puts a file in the person's downloads. */
export function download(name: string, what: BlobPart, type = "application/json"): void {
  const url = URL.createObjectURL(new Blob([what], { type }));
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
  notify({ message: `${name} is in your downloads` });
}

export const fileNameOf = (name: string, ending: string) =>
  `${name.replace(/[^\p{L}\p{N} _-]/gu, "").trim() || "workflow"}.${ending}`;

/** Saves a new workflow and answers its ID. */
export async function createWorkflow(made: Partial<Workflow> & { name: string }): Promise<string> {
  const base = emptyWorkflow(made.name, made.folderId ?? null);
  const workflow = made.blocks ? asWorkflow(made, base) : base;
  await askHost("save", { workflow: { ...workflow, id: base.id } });
  return base.id;
}

/** Creates and deploys (or saves paused) a `schedule -> bot` workflow in Automations on this computer. */
export async function createScheduledBotWorkflow(input: {
  name: string;
  botId: string;
  cron: string;
  timezone: string;
  prompt: string;
  enabled?: boolean;
}): Promise<string> {
  const base = emptyWorkflow(input.name, null);
  const workflow: Workflow = {
    ...base,
    blocks: {
      schedule: {
        id: "schedule",
        type: "schedule",
        name: "Schedule",
        position: { x: 80, y: 140 },
        values: {
          schedule: { cron: input.cron, timezone: input.timezone },
          inputs: [],
        },
        enabled: true,
      },
      bot: {
        id: "bot",
        type: "bot",
        name: "Bot",
        position: { x: 420, y: 140 },
        values: {
          bot: input.botId,
          prompt: input.prompt,
        },
        enabled: true,
      },
    },
    edges: [
      {
        id: "schedule->bot",
        source: "schedule",
        sourceHandle: "source",
        target: "bot",
      },
    ],
  };
  await askHost("save", { workflow });
  if (input.enabled !== false) {
    await askHost("deploy", { id: workflow.id });
  }
  return workflow.id;
}
