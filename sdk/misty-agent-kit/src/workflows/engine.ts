import { coreBlock, isContainer, isTrigger } from "./blocks.ts";
import { valuesOf } from "./fields.ts";
import { handlers } from "./handlers.ts";
import type { Host } from "./host.ts";
import { asText, fillJson, fillText, bindCode, referenceName, type Lookup } from "./references.ts";
import { runService } from "./services.ts";
import type { Block, BlockLog, Edge, RunRequest, RunResult, Workflow } from "./types.ts";

export const mostDepth = 10;
export const mostTurns = 1000;

/** Which turn of a loop or branch of a parallel a block runs in. */
export interface Turn {
  container: Block;
  index: number;
  item?: unknown;
  items?: unknown[];
  outer?: Turn;
}

/** Ends the run early with an answer. */
class Finished extends Error {}
export class Cancelled extends Error {}

const sleepBetweenTries = (attempt: number, first: number) => first * 2 ** (attempt - 1);

export class Run {
  readonly workflow: Workflow;
  readonly variables: Map<string, unknown>;
  /** What each block answered last, by block, for blocks outside a turn, and by key inside one. */
  private readonly outputs = new Map<string, unknown>();
  private readonly byName = new Map<string, Block>();
  private last: unknown;
  private stopped: Error | undefined;

  constructor(
    readonly host: Host,
    readonly request: RunRequest,
  ) {
    this.workflow = request.workflow;
    for (const block of Object.values(this.workflow.blocks))
      this.byName.set(referenceName(block.name), block);
    this.variables = new Map(
      this.workflow.variables.map((variable) => [
        referenceName(variable.name),
        readVariable(variable),
      ]),
    );
  }

  async start(): Promise<RunResult> {
    const { blocks } = this.workflow;
    const from =
      (this.request.from ? blocks[this.request.from] : undefined) ??
      Object.values(blocks).find((block) => block.type === "start" && block.enabled) ??
      Object.values(blocks).find((block) => isTrigger(block.type) && block.enabled);
    if (!from) return { status: "failed", error: "This workflow has no Start block." };
    try {
      const top = Object.values(blocks).filter((block) => !block.parentId);
      await this.graph(top, [from.id], undefined);
      return { status: "done", output: this.last };
    } catch (error) {
      // Blocks beside the one that ended the run stop at their next step.
      this.stopped ??= new Cancelled();
      if (error instanceof Finished) return { status: "done", output: this.last };
      if (error instanceof Cancelled) return { status: "cancelled" };
      return { status: "failed", error: error instanceof Error ? error.message : String(error) };
    }
  }

  cancel(): void {
    this.stopped = new Cancelled();
  }

  /** Runs some blocks in the order their lines give them, side by side where they can. */
  private async graph(
    blocks: Block[],
    starts: string[],
    turn: Turn | undefined,
  ): Promise<unknown[]> {
    const members = new Map(
      blocks.filter((block) => block.enabled).map((block) => [block.id, block]),
    );
    const out = new Map<string, Edge[]>();
    const all = this.workflow.edges.filter(
      (edge) => members.has(edge.source) && members.has(edge.target) && edge.source !== edge.target,
    );
    for (const edge of all) out.set(edge.source, [...(out.get(edge.source) ?? []), edge]);
    const reached = new Set<string>();
    const visit = [...starts];
    while (visit.length) {
      const id = visit.pop()!;
      if (reached.has(id) || !members.has(id)) continue;
      reached.add(id);
      for (const edge of out.get(id) ?? []) visit.push(edge.target);
    }
    const wanted = this.wanted(all, reached);
    const incoming = new Map<string, Edge[]>();
    for (const edge of all)
      if (wanted.has(edge.source) && wanted.has(edge.target))
        incoming.set(edge.target, [...(incoming.get(edge.target) ?? []), edge]);

    const settled = new Map<string, boolean>();
    const begun = new Set<string>();
    const ends: { at: number; output: unknown }[] = [];
    const order = [...members.keys()];
    const running = new Set<Promise<void>>();
    let failed: unknown;

    const settle = (id: string, live: (edge: Edge) => boolean) => {
      const next = new Set<string>();
      for (const edge of out.get(id) ?? []) {
        if (!wanted.has(edge.target)) continue;
        settled.set(edge.id, live(edge));
        next.add(edge.target);
      }
      for (const target of next) consider(target);
    };
    const consider = (id: string) => {
      if (begun.has(id)) return;
      const lines = incoming.get(id) ?? [];
      if (!starts.includes(id) && lines.some((edge) => !settled.has(edge.id))) return;
      begun.add(id);
      if (!starts.includes(id) && !lines.some((edge) => settled.get(edge.id))) {
        settle(id, () => false);
        return;
      }
      const work = this.block(members.get(id)!, turn)
        .then(({ output, error, selected }) => {
          const goes = (edge: Edge) => {
            if (edge.sourceHandle === "error") return error !== undefined;
            if (error !== undefined) return false;
            if (/^(condition|route)-/.test(edge.sourceHandle))
              return edge.sourceHandle === selected;
            return edge.sourceHandle !== "inside";
          };
          if (!(out.get(id) ?? []).some((edge) => wanted.has(edge.target) && goes(edge)))
            ends.push({ at: order.indexOf(id), output });
          if (failed === undefined && !this.stopped) settle(id, goes);
        })
        .catch((error: unknown) => {
          failed ??= error;
        })
        .finally(() => running.delete(work));
      running.add(work);
    };
    for (const id of starts) if (wanted.has(id)) consider(id);
    while (running.size) {
      await Promise.race(running);
      if (failed !== undefined) throw failed;
    }
    if (failed !== undefined) throw failed;
    const stuck = [...wanted].filter((id) => !begun.has(id));
    if (stuck.length)
      throw new Error(
        `${members.get(stuck[0]!)!.name} waits for itself: its lines go round in a circle.`,
      );
    return ends.sort((a, b) => a.at - b.at).map((end) => end.output);
  }

  /** Everything that can be reached, or only what leads to the block it should stop at. */
  private wanted(edges: Edge[], reached: Set<string>): Set<string> {
    const { until } = this.request;
    if (!until || !reached.has(until)) return reached;
    const back = new Set<string>();
    const visit = [until];
    while (visit.length) {
      const id = visit.pop()!;
      if (back.has(id) || !reached.has(id)) continue;
      back.add(id);
      for (const edge of edges) if (edge.target === id) visit.push(edge.source);
    }
    return back;
  }

  private async block(
    block: Block,
    turn: Turn | undefined,
  ): Promise<{ output: unknown; error?: string; selected?: string }> {
    this.check();
    const key = keyOf(block.id, turn);
    const kept = this.request.journal?.[key];
    if (kept !== undefined) {
      this.remember(block, turn, kept);
      return { output: kept, ...outcome(kept) };
    }
    const log: BlockLog = {
      key,
      blockId: block.id,
      name: block.name,
      type: block.type,
      status: "running",
      startedAt: this.host.now(),
    };
    this.host.report(log);
    const attempts = Math.min(Math.max(1, block.retry?.attempts ?? 1), 10);
    for (let attempt = 1; ; attempt++) {
      try {
        const output = await this.work(block, turn, log);
        this.check();
        this.remember(block, turn, output);
        this.host.report(
          this.host.hide({ ...log, status: "done", endedAt: this.host.now(), output }),
        );
        if (block.type === "response") throw new Finished();
        return { output, ...outcome(output) };
      } catch (error) {
        if (error instanceof Finished) throw error;
        if (this.stopped || error instanceof Cancelled) {
          this.host.report({ ...log, status: "skipped", endedAt: this.host.now() });
          throw error;
        }
        const message = this.host.hide(error instanceof Error ? error.message : String(error));
        if (attempt < attempts) {
          await this.host.sleep(sleepBetweenTries(attempt, block.retry?.delayMs ?? 1000));
          continue;
        }
        const caught = this.workflow.edges.some(
          (edge) => edge.source === block.id && edge.sourceHandle === "error",
        );
        const output = { error: message };
        this.host.report(
          this.host.hide({
            ...log,
            status: "failed",
            endedAt: this.host.now(),
            error: message,
            ...(caught ? { output } : {}),
          }),
        );
        if (!caught) throw new Error(`${block.name}: ${message}`);
        this.remember(block, turn, output);
        return { output, error: message };
      }
    }
  }

  private async work(block: Block, turn: Turn | undefined, log: BlockLog): Promise<unknown> {
    const lookup = this.lookup(turn);
    const core = coreBlock(block.type);
    const values = core ? valuesOf(core.fields, block.values) : block.values;
    const saw = (input: unknown) => {
      log.input = input;
      this.host.report(this.host.hide({ ...log }));
    };
    if (isContainer(block.type)) return this.container(block, values, turn, saw);
    const handler = handlers[block.type];
    if (handler) return handler({ run: this, block, values, turn, lookup, log, saw });
    if (core) throw new Error(`Misty can't run ${core.name} yet.`);
    const inputs = Object.fromEntries(
      Object.entries(values).map(([id, value]) => [id, fillField(value, lookup)]),
    );
    saw(inputs);
    return runService(this.host, block.type, inputs);
  }

  private async container(
    block: Block,
    values: Record<string, unknown>,
    turn: Turn | undefined,
    saw: (input: unknown) => void,
  ): Promise<unknown> {
    const inside = Object.values(this.workflow.blocks).filter((each) => each.parentId === block.id);
    const starts = this.workflow.edges
      .filter((edge) => edge.source === block.id && edge.sourceHandle === "inside")
      .map((edge) => edge.target);
    const lookup = this.lookup(turn);
    const kind = String(values.kind);
    const results: unknown[] = [];
    const body = async (index: number, items?: unknown[]) => {
      this.check();
      const inner: Turn = {
        container: block,
        index,
        ...(items ? { item: items[index], items } : {}),
        ...(turn ? { outer: turn } : {}),
      };
      const ends = await this.graph(inside, starts, inner);
      results[index] = ends.length === 1 ? ends[0] : ends;
    };
    const each = kind === "forEach" || kind === "collection";
    const items = each ? readItems(values.items, lookup) : undefined;
    const count = items
      ? items.length
      : Math.trunc(Number(asText(fillText(asText(values.count), lookup))));

    if (block.type === "parallel") {
      if (!Number.isFinite(count) || count < 0) throw new Error("It needs a number of times.");
      if (count > mostTurns) throw new Error(`It can run at most ${mostTurns} branches.`);
      saw(items ? { items } : { count });
      let next = 0;
      const lane = async () => {
        while (next < count) await body(next++, items);
      };
      const atOnce = Math.min(Math.max(1, Number(values.atOnce) || 5), 20, count);
      await Promise.all(Array.from({ length: atOnce }, lane));
      return { results };
    }
    if (kind === "while" || kind === "doWhile") {
      saw({ check: values.check });
      for (let index = 0; ; index++) {
        if (index >= mostTurns) throw new Error(`It stopped after ${mostTurns} turns.`);
        if (index > 0 || kind === "while") {
          const inner: Turn = { container: block, index, ...(turn ? { outer: turn } : {}) };
          if (!(await this.isTrue(asText(values.check), this.lookup(inner)))) break;
        }
        await body(index);
      }
      return { results };
    }
    if (!Number.isFinite(count) || count < 0) throw new Error("It needs a number of times.");
    if (count > mostTurns) throw new Error(`It can take at most ${mostTurns} turns.`);
    saw(items ? { items } : { count });
    for (let index = 0; index < count; index++) await body(index, items);
    return { results };
  }

  async isTrue(check: string, lookup: Lookup): Promise<boolean> {
    if (!check.trim()) return false;
    const { code, values } = bindCode(check, lookup);
    const { result } = await this.host.code({
      code: `return Boolean(${code.trim().replace(/;+$/, "")}\n);`,
      values,
      timeoutMs: 5000,
    });
    return result === true;
  }

  /** Runs another workflow as a part of this one. */
  async child(id: string, input: Record<string, unknown>, key: string): Promise<unknown> {
    const depth = (this.request.depth ?? 0) + 1;
    if (depth > mostDepth)
      throw new Error(`Workflows can call each other at most ${mostDepth} deep.`);
    const workflow = await this.host.workflow(id);
    const host: Host = {
      ...this.host,
      report: (log) => this.host.report({ ...log, key: `${key}/${log.key}` }),
      answer: (at, question) => this.host.answer(`${key}/${at}`, question),
      chat: (request) => this.host.chat({ ...request, key: `${key}/${request.key}` }),
      bot: (request) => this.host.bot({ ...request, key: `${key}/${request.key}` }),
      until: (at, time) => this.host.until(`${key}/${at}`, time),
    };
    const prefix = `${key}/`;
    const journal = Object.fromEntries(
      Object.entries(this.request.journal ?? {})
        .filter(([at]) => at.startsWith(prefix))
        .map(([at, value]) => [at.slice(prefix.length), value]),
    );
    const run = new Run(host, {
      runId: this.request.runId,
      workflow,
      input,
      trigger: "workflow",
      journal,
      depth,
      outside: this.request.outside,
    });
    const result = await run.start();
    if (result.status === "done") return result.output;
    throw new Error(`${workflow.name}: ${result.error ?? "It was stopped."}`);
  }

  lookup(turn: Turn | undefined): Lookup {
    return {
      secret: (name) => this.host.secret(name),
      root: (written) => {
        const name = referenceName(written);
        if (name === "variable" || name === "variables")
          return { value: Object.fromEntries(this.variables) };
        for (let at = turn; at; at = at.outer) {
          const { container } = at;
          if (name === container.type || name === referenceName(container.name))
            return {
              value: { index: at.index, currentItem: at.item, item: at.item, items: at.items },
            };
        }
        const block = this.byName.get(name);
        if (!block) return undefined;
        for (let at = turn; at; at = at.outer) {
          const key = keyOf(block.id, at);
          if (this.outputs.has(key)) return { value: this.outputs.get(key) };
        }
        return { value: this.outputs.get(block.id) };
      },
    };
  }

  private remember(block: Block, turn: Turn | undefined, output: unknown): void {
    this.outputs.set(keyOf(block.id, turn), output);
    // A loop's next turn, and what comes after the loop, can read the newest answer.
    this.outputs.set(block.id, output);
    if (!turn) this.last = block.type === "response" ? (output as { data?: unknown }).data : output;
    else if (block.type === "response") this.last = (output as { data?: unknown }).data;
  }

  private check(): void {
    if (this.stopped) throw this.stopped;
  }
}

export function keyOf(id: string, turn: Turn | undefined): string {
  let path = "";
  for (let at = turn; at; at = at.outer) path = `${at.container.id}.${at.index}/${path}`;
  return path + id;
}

function outcome(output: unknown): { error?: string; selected?: string } {
  const seen = output as {
    error?: unknown;
    selectedOption?: unknown;
    selectedRoute?: unknown;
  } | null;
  if (!seen || typeof seen !== "object") return {};
  if (typeof seen.selectedOption === "string")
    return { selected: `condition-${seen.selectedOption}` };
  if (typeof seen.selectedRoute === "string") return { selected: `route-${seen.selectedRoute}` };
  const keys = Object.keys(seen);
  if (keys.length === 1 && typeof seen.error === "string") return { error: seen.error };
  return {};
}

function readVariable(variable: Workflow["variables"][number]): unknown {
  if (variable.type === "number") return Number(variable.value);
  if (variable.type === "boolean") return variable.value === "true";
  if (variable.type !== "json") return variable.value;
  try {
    return JSON.parse(variable.value || "null");
  } catch {
    return variable.value;
  }
}

function readItems(value: unknown, lookup: Lookup): unknown[] {
  let items = typeof value === "string" ? fillJson(value, lookup) : value;
  if (typeof items === "string") {
    const lines = items;
    try {
      items = JSON.parse(lines);
    } catch {
      items = lines.split(/\r?\n/).filter((line) => line.trim());
    }
  }
  if (Array.isArray(items)) return items;
  if (items && typeof items === "object")
    return Object.entries(items).map(([key, item]) => ({ key, value: item }));
  throw new Error("It needs a list of items.");
}

/** A service's fields reach it as text, the way they were typed: its own rules read JSON from them. */
function fillField(value: unknown, lookup: Lookup): unknown {
  if (typeof value === "string")
    return asText(
      /^\s*(\[|\{(?!\{))/.test(value) ? fillJson(value, lookup) : fillText(value, lookup),
    );
  if (Array.isArray(value)) return value.map((item) => fillField(item, lookup));
  if (value && typeof value === "object")
    return Object.fromEntries(
      Object.entries(value).map(([key, item]) => [key, fillField(item, lookup)]),
    );
  return value;
}
