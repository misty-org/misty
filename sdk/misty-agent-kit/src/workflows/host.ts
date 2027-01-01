import type { BlockLog, Workflow } from "./types.ts";

export interface HttpRequest {
  url: string;
  method: string;
  headers: Record<string, string>;
  /** Text, or bytes as base64. */
  body?: string;
  bodyBase64?: string;
  timeoutMs?: number;
}

export interface HttpAnswer {
  status: number;
  statusText: string;
  url: string;
  headers: Record<string, string>;
  bodyBase64: string;
}

export interface ServiceModule {
  block: {
    subBlocks: { id: string; canonicalParamId?: string }[];
    inputs?: Record<string, { type?: string } | string>;
    tools: {
      access: string[];
      config?: {
        tool?(params: Record<string, unknown>): string;
        params?(params: Record<string, unknown>): Record<string, unknown>;
      };
    };
  };
  tools: Record<string, ServiceTool>;
}

export interface ServiceTool {
  id: string;
  name: string;
  description: string;
  effect?: string;
  params: Record<
    string,
    {
      type?: string;
      required?: boolean;
      visibility?: string;
      description?: string;
      default?: unknown;
    }
  >;
  oauth?: { credentialParams?: Record<string, string> };
  request: {
    url: string | ((params: Record<string, unknown>) => string);
    method: string | ((params: Record<string, unknown>) => string);
    headers?(params: Record<string, unknown>): Record<string, string>;
    body?(params: Record<string, unknown>): unknown;
  };
  directExecution?(params: Record<string, unknown>): Promise<ToolAnswer | undefined>;
  transformResponse?(
    response: Response,
    params: Record<string, unknown>,
    context: { signal?: AbortSignal },
  ): Promise<ToolAnswer>;
  postProcess?(
    result: ToolAnswer,
    params: Record<string, unknown>,
    execute: (tool: string, params: Record<string, unknown>) => Promise<ToolAnswer>,
  ): Promise<ToolAnswer>;
}

export interface ToolAnswer {
  success: boolean;
  output: Record<string, unknown>;
  error?: string;
}

/** What the engine asks the computer for. Everything outside the graph goes through here. */
export interface Host {
  now(): number;
  sleep(ms: number): Promise<void>;
  http(request: HttpRequest): Promise<HttpAnswer>;
  /** Asks one of the person's agents something, without tools of its own. */
  ask(question: { agent: string; model: string; rules: string; text: string }): Promise<{
    text: string;
    agent: string;
  }>;
  /** Runs someone's own code, apart from everything else. */
  code(request: {
    code: string;
    values: Record<string, unknown>;
    timeoutMs: number;
  }): Promise<{ result: unknown; logs: string[] }>;
  service(type: string): Promise<ServiceModule>;
  /** The fields of a saved account. */
  account(id: string): Promise<Record<string, string>>;
  secret(name: string): string | undefined;
  /** Puts names back where a secret's value stands. */
  hide<T>(value: T): T;
  workflow(id: string): Promise<Workflow>;
  store(action: string, input: Record<string, unknown>): Promise<unknown>;
  /** Waits for the person. The run can be put away until they answer. */
  answer(key: string, question: unknown): Promise<Record<string, unknown>>;
  /** Lets an agent work in a folder in a Build chat, and waits for its answer. */
  chat(request: {
    key: string;
    prompt: string;
    title: string;
    agent: string;
    model: string;
    mode: string;
    folders: unknown;
    base: string;
  }): Promise<{ chat: string; answer: string; folder: string; branch: string }>;
  /** Asks one of the person's Bots on this computer to do something in its chat, and waits for its reply. */
  bot(request: {
    key: string;
    bot: string;
    prompt: string;
    outside: boolean;
  }): Promise<{ answer: string; bot: string; chat: string }>;
  /** Waits until a time, also when Misty restarts before it. */
  until(key: string, time: number): Promise<void>;
  report(log: BlockLog): void;
}
