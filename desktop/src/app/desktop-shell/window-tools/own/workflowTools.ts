import { coreBlocks, type Block, type BlockForm, type Workflow } from "@misty/agent-kit/workflows";
import { shownForm, withIds, writingGuide } from "@features/automations/panel/builder";
import { tidy } from "@features/automations/tidyWorkflow";
import { editorFor } from "@features/automations/workflowEditor";
import { createWorkflow, withKept, workflowText } from "@features/automations/workflowFiles";
import { asWorkflow, emptyWorkflow } from "@features/automations/workflowGraph";
import {
  askHost,
  readWorkflow,
  serviceForm,
  startRun,
  type Run,
  type RunDetails,
  type Version,
} from "@features/automations/workflowHost";
import { loadList, useListStore } from "@features/automations/workflowLists";
import { freeWorkflowName } from "@features/automations/workflowActions";
import {
  dateOf,
  has,
  needAgreement,
  text,
  type Input,
} from "@app/desktop-shell/window-tools/hub/shared";

const isCore = (type: string) => coreBlocks.some((block) => block.type === type);
const SECRET = /\{\{\s*(\w+)\s*\}\}/g;
const MOST_INSIDE = 4;
/** Blocks with code in them, of their own or as a tool of their agent. */
const RUNS_CODE = new Set(["function", "agent"]);

const secretsIn = (value: unknown) =>
  new Set([...(JSON.stringify(value) ?? "").matchAll(SECRET)].map((found) => found[1]!));

async function lists() {
  await Promise.all((["overview", "services", "tables", "bases", "bots"] as const).map(loadList));
  return useListStore.getState().lists;
}

async function formsOf(workflow: Workflow): Promise<Record<string, BlockForm>> {
  const types = new Set(Object.values(workflow.blocks).map(({ type }) => type));
  const wanted = [...types].filter((type) => !isCore(type));
  return Object.fromEntries(
    await Promise.all(wanted.map(async (type) => [type, await serviceForm(type)] as const)),
  );
}

/** A workflow as an agent may read it: without the accounts it uses and the keys typed into it. */
async function readable(workflow: Workflow) {
  return JSON.parse(workflowText(workflow, await formsOf(workflow))) as unknown;
}

/** The services an agent block may call by itself. */
function toolsOf({ values }: Block) {
  const tools = Array.isArray(values.tools) ? (values.tools as Record<string, unknown>[]) : [];
  const named = (kind: string, field: string) =>
    tools.filter((tool) => tool?.kind === kind).map((tool) => text(tool[field]));
  return { services: named("service", "service"), workflows: named("workflow", "workflow") };
}

/** What of the owner's a workflow acts with: saved secrets, keys typed into a field, and connected accounts. */
async function actsWith(workflow: Workflow, depth = 0): Promise<Set<string>> {
  const found = new Set<string>();
  for (const block of Object.values(workflow.blocks)) {
    for (const name of secretsIn(block.values)) found.add(`the secret ${name}`);
    const tools = toolsOf(block);
    const services = isCore(block.type) ? tools.services : [block.type, ...tools.services];
    for (const service of services) found.add(`your ${service} account`);
    const form = coreBlocks.find(({ type }) => type === block.type);
    for (const field of form?.fields ?? [])
      if ((field.password || field.type === "account") && block.values[field.id])
        found.add(`the key or account in “${block.name}”`);
    const inside = [
      ...tools.workflows,
      block.type === "workflow" ? text(block.values.workflow) : "",
    ];
    for (const id of inside.filter(Boolean)) {
      if (depth >= MOST_INSIDE) found.add("other workflows inside it");
      else for (const each of await actsWith(await readWorkflow(id), depth + 1)) found.add(each);
    }
  }
  return found;
}

/** Secrets may go where a request goes, which the owner sees. Code could write one in a way nobody recognises. */
function needSafeSecrets(next: Workflow, before: Workflow | undefined) {
  for (const [id, block] of Object.entries(next.blocks)) {
    if (block.type === "api" || !isCore(block.type)) continue;
    const had = secretsIn(before?.blocks[id]?.values);
    const added = [...secretsIn(block.values)].filter((name) => !had.has(name));
    const changed = JSON.stringify(block.values) !== JSON.stringify(before?.blocks[id]?.values);
    if (added.length || (RUNS_CODE.has(block.type) && changed && had.size))
      throw new Error(
        `“${block.name}” uses a saved secret. An agent can use one only in an api block or in a service's own block. Ask the owner to write this block themselves.`,
      );
  }
  if (secretsIn(next.variables).size > secretsIn(before?.variables).size)
    throw new Error("An agent can't put a saved secret in a variable.");
}

/** The owner agrees to a workflow that acts as them, and to just what they were shown. */
async function needOwner(workflow: Workflow, title: string) {
  const uses = await actsWith(workflow);
  if (!uses.size) return;
  await needAgreement(`“${workflow.name}” uses ${[...uses].join(", ")}.`, title);
  const now = await readWorkflow(workflow.id);
  if (now.updatedAt !== workflow.updatedAt)
    throw new Error("The workflow changed while the owner was asked. Ask again.");
}

/** An open editor holds what the person just typed. That is saved first, so nothing of it is lost. */
async function settled(id: string): Promise<Workflow> {
  const editor = editorFor(id);
  if (editor.store.getState().workflow) await editor.save();
  return readWorkflow(id);
}

const shownRun = ({
  id,
  workflowId,
  workflowName,
  version,
  trigger,
  status,
  error,
  ...run
}: Run) => ({
  id,
  workflowId,
  workflow: workflowName,
  version,
  startedBy: trigger,
  status,
  ...(error ? { error } : {}),
  startedAt: dateOf(run.startedAt),
  endedAt: dateOf(run.endedAt),
  ...(run.asks ? { waitsForOwner: run.asks } : {}),
});

const rowsOf = (value: unknown) =>
  Array.isArray(value) ? (value as Record<string, unknown>[]) : [];

export const workflowTools = {
  "workflows.list": async () => {
    const { overview } = await lists();
    return {
      workflows: (overview?.workflows ?? []).map((each) => ({
        id: each.id,
        name: each.name,
        description: each.description,
        live: each.live !== null,
        version: each.live,
        paused: each.paused,
        nextRunAt: dateOf(each.nextRunAt),
        listensFor: each.listens,
        ...(each.trouble ? { trouble: each.trouble } : {}),
      })),
    };
  },

  "workflows.get": async (input: Input) => {
    const workflow = await settled(text(input.workflowId));
    return { id: workflow.id, locked: workflow.locked, workflow: await readable(workflow) };
  },

  "workflows.blocks": async (input: Input) => {
    const { services = [], tables, bases, bots } = await lists();
    const types = Array.isArray(input.types) ? input.types.map(String) : [];
    if (types.length) {
      const known = new Set(services.map(({ type }) => type));
      const unknown = types.find((type) => !known.has(type));
      if (unknown)
        throw new Error(`There is no service "${unknown}". Leave types out to see them all.`);
      return { services: await Promise.all(types.slice(0, 10).map(shownForm)) };
    }
    return {
      guide: writingGuide(services),
      timezone: Intl.DateTimeFormat().resolvedOptions().timeZone,
      tables: tables?.map(({ id, name, columns }) => ({ id, name, columns })),
      knowledgeBases: bases?.map(({ id, name }) => ({ id, name })),
      bots,
    };
  },

  "workflows.save": async (input: Input) => {
    const { services = [] } = await lists();
    const id = text(input.workflowId);
    const before = id ? await settled(id) : undefined;
    if (before?.locked) throw new Error("The owner locked this workflow. Ask them to unlock it.");
    const name = text(input.name);
    const base = before ?? emptyWorkflow(name || "New workflow");
    const made = withIds(asWorkflow(input.workflow, base));
    const strange = Object.values(made.blocks).find(
      ({ type }) => !isCore(type) && !services.some((service) => service.type === type),
    );
    if (strange)
      throw new Error(`There is no block of type "${strange.type}". workflows_blocks lists them.`);
    const next = tidy({ ...made, name: name || base.name });
    needSafeSecrets(next, before);
    if (!before) {
      const newId = await createWorkflow({ ...next, name: freeWorkflowName(next.name) });
      return { id: newId, saved: true, live: false };
    }
    const kept = withKept(next, before, await formsOf(before));
    const editor = editorFor(id);
    // In an open editor the change is one step back for the owner.
    if (editor.store.getState().workflow) {
      editor.change(() => kept);
      await editor.save();
    } else await askHost("save", { workflow: kept, was: before.updatedAt });
    return { id, saved: true };
  },

  "workflows.deploy": async (input: Input) => {
    const id = text(input.workflowId);
    const draft = await settled(id);
    const { number } = input;
    const shown =
      typeof number === "number"
        ? {
            ...(await askHost<Workflow>("version.get", { id, number })),
            id,
            updatedAt: draft.updatedAt,
          }
        : draft;
    await needOwner({ ...shown, name: draft.name }, "Put this workflow live?");
    const made = await askHost<{ number: number }>("deploy", {
      id,
      ...(typeof number === "number" ? { number } : {}),
    });
    return { id, live: true, version: made.number };
  },

  "workflows.undeploy": async (input: Input) => {
    await askHost("undeploy", { id: text(input.workflowId) });
    return { live: false };
  },

  "workflows.delete": async (input: Input) => {
    await askHost("delete", { id: text(input.workflowId) });
    return { deleted: true };
  },

  "workflows.run": async (input: Input) => {
    const id = text(input.workflowId);
    const draft = await settled(id);
    const live = input.live === true;
    let shown = draft;
    if (live) {
      const row = (await lists()).overview?.workflows.find((each) => each.id === id);
      if (!row || row.live === null)
        throw new Error("It isn't live. Leave live out to run the draft.");
      shown = {
        ...(await askHost<Workflow>("version.get", { id, number: row.live })),
        id,
        name: draft.name,
        updatedAt: draft.updatedAt,
      };
    }
    if (secretsIn(input.input).size)
      throw new Error("The input of a run can't name a saved secret.");
    await needOwner(shown, "Run this workflow?");
    const run = await startRun({
      id,
      ...(live ? { live } : {}),
      ...(input.input && typeof input.input === "object"
        ? { input: input.input as Record<string, unknown> }
        : {}),
    });
    return { ...shownRun(run), note: "It runs on its own. workflows_run_get says how it goes." };
  },

  "workflows.runs": async (input: Input) => {
    const runs = await askHost<Run[]>("runs", {
      ...(text(input.workflowId) ? { workflow: text(input.workflowId) } : {}),
      ...(text(input.status) ? { status: text(input.status) } : {}),
      limit: Number(input.limit) || 20,
    });
    return { runs: runs.map(shownRun) };
  },

  "workflows.run_get": async (input: Input) => {
    const run = await askHost<RunDetails>("run.get", { run: text(input.runId) });
    // The workflow as it ran stays out: its blocks can hold accounts and keys.
    return { ...shownRun(run), output: run.output, steps: run.steps, questions: run.questions };
  },

  "workflows.cancel": async (input: Input) => {
    await askHost("cancel", { run: text(input.runId) });
    return { stopped: true };
  },

  "workflows.versions": async (input: Input) => {
    const versions = await askHost<Version[]>("versions", { id: text(input.workflowId) });
    return {
      versions: versions.map(({ createdAt, ...version }) => ({
        ...version,
        createdAt: dateOf(createdAt),
      })),
    };
  },

  "tables.list": async () => {
    await loadList("tables");
    return { tables: useListStore.getState().lists.tables ?? [] };
  },

  "tables.read": (input: Input) =>
    askHost("table.rows", { table: text(input.tableId), from: Number(input.from) || 0 }),

  "tables.save": (input: Input) =>
    askHost("table.save", {
      ...(text(input.tableId) ? { id: text(input.tableId) } : {}),
      name: text(input.name),
      columns: input.columns,
    }),

  "tables.add_rows": async (input: Input) => {
    const rows = await askHost<unknown[]>("table.add", {
      table: text(input.tableId),
      rows: rowsOf(input.rows),
    });
    return { rows };
  },

  "tables.set_row": (input: Input) =>
    askHost("table.set", {
      table: text(input.tableId),
      row: text(input.rowId),
      data: input.row,
    }),

  "tables.remove_rows": async (input: Input) => {
    await askHost("table.drop", { table: text(input.tableId), rows: input.rowIds });
    return { removed: true };
  },

  "tables.delete": async (input: Input) => {
    await askHost("table.remove", { id: text(input.tableId) });
    return { deleted: true };
  },

  "knowledge.list": async () => {
    await loadList("bases");
    return { bases: useListStore.getState().lists.bases ?? [] };
  },

  "knowledge.search": (input: Input) =>
    askHost("knowledge.search", {
      base: text(input.baseId),
      query: text(input.query),
      limit: Number(input.limit) || 10,
    }),

  "knowledge.save": async (input: Input) => {
    await loadList("bases");
    const id = text(input.baseId);
    const before = useListStore.getState().lists.bases?.find((base) => base.id === id);
    if (id && !before)
      throw new Error("There is no such knowledge base. knowledge_list names them.");
    return askHost("base.save", {
      ...(id ? { id } : {}),
      name: text(input.name),
      description: has(input, "description")
        ? text(input.description)
        : (before?.description ?? ""),
    });
  },

  "knowledge.documents": async (input: Input) => ({
    documents: await askHost("documents", { base: text(input.baseId) }),
  }),

  "knowledge.read": (input: Input) => askHost("document", { id: text(input.documentId) }),

  "knowledge.add": (input: Input) =>
    askHost("document.add", {
      base: text(input.baseId),
      name: text(input.name),
      content: String(input.content ?? ""),
    }),

  "knowledge.remove": async (input: Input) => {
    await askHost("document.delete", { id: text(input.documentId) });
    return { deleted: true };
  },

  "knowledge.delete": async (input: Input) => {
    await askHost("base.delete", { id: text(input.baseId) });
    return { deleted: true };
  },
};
