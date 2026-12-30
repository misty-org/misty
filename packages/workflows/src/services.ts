import { direct, Sender } from "./direct/index.ts";
import type { Host, ServiceModule, ServiceTool, ToolAnswer } from "./host.ts";

type Params = Record<string, unknown>;

const base64Bytes = (text: string) => Uint8Array.from(atob(text), (char) => char.charCodeAt(0));

function toBase64(bytes: Uint8Array): string {
  let text = "";
  for (let at = 0; at < bytes.length; at += 8192)
    text += String.fromCharCode(...bytes.subarray(at, at + 8192));
  return btoa(text);
}

function parseJsonInputs(module: ServiceModule, params: Params): Params {
  const out = { ...params };
  for (const [key, schema] of Object.entries(module.block.inputs ?? {})) {
    const type = typeof schema === "string" ? schema : schema.type;
    const value = out[key];
    if ((type !== "json" && type !== "array") || typeof value !== "string") continue;
    if (!/^\s*[[{"]/.test(value)) continue;
    try {
      out[key] = JSON.parse(value);
    } catch {
      // A plain text is a fair value too.
    }
  }
  return out;
}

/** Gives numbers and switches written as text the type the action asks for. */
function typed(tool: ServiceTool, params: Params): Params {
  const out = { ...params };
  for (const [key, schema] of Object.entries(tool.params)) {
    const value = out[key];
    if (value === undefined && schema.default !== undefined) out[key] = schema.default;
    if (typeof value !== "string") continue;
    if (schema.type === "number" && value.trim() && !Number.isNaN(Number(value)))
      out[key] = Number(value);
    if (schema.type === "boolean" && /^(true|false)$/i.test(value.trim()))
      out[key] = value.trim().toLowerCase() === "true";
  }
  return out;
}

function problemOf(data: unknown, status: number, text: string): string {
  const seen = data as Record<string, unknown> | null;
  const nested = seen?.error as Record<string, unknown> | string | undefined;
  const errors = seen?.errors as { message?: string }[] | undefined;
  const found =
    (typeof nested === "string" ? nested : (nested?.message as string)) ??
    (seen?.message as string) ??
    (seen?.error_description as string) ??
    (seen?.detail as string) ??
    errors?.[0]?.message;
  const said = typeof found === "string" ? found : text.slice(0, 300).trim();
  return said ? `It answered ${status}: ${said}` : `It answered ${status}.`;
}

async function call(host: Host, tool: ServiceTool, params: Params): Promise<ToolAnswer> {
  if (tool.directExecution) {
    const direct = await tool.directExecution(params);
    if (direct) return direct;
  }
  const { request } = tool;
  const url = typeof request.url === "function" ? request.url(params) : request.url;
  const method = (
    typeof request.method === "function" ? request.method(params) : request.method
  ).toUpperCase();
  const headers: Record<string, string> = {};
  for (const [key, value] of Object.entries(request.headers?.(params) ?? {}))
    if (value !== undefined && value !== null) headers[key] = String(value);
  const plain = method === "GET" || method === "HEAD";
  let body = plain ? undefined : request.body?.(params);
  let bodyBase64: string | undefined;
  if (body instanceof FormData) {
    // The runtime's own FormData writes itself, with the mark that parts it in its type.
    const sent = await (
      body as unknown as { write(): Promise<{ type: string; bytes: Uint8Array }> }
    ).write();
    for (const key of Object.keys(headers)) if (/^content-type$/i.test(key)) delete headers[key];
    headers["Content-Type"] = sent.type;
    bodyBase64 = toBase64(sent.bytes);
    body = undefined;
  } else if (body instanceof Uint8Array) {
    bodyBase64 = toBase64(body);
    body = undefined;
  } else if (body instanceof URLSearchParams) body = body.toString();
  else if (body && typeof body === "object") {
    if (typeof (body as { body?: unknown }).body === "string")
      body = (body as { body: string }).body;
    else {
      const form = Object.entries(headers).some(
        ([key, value]) => /^content-type$/i.test(key) && /x-www-form-urlencoded/i.test(value),
      );
      if (form) {
        const pairs = Object.entries(body).filter(
          ([, value]) => value !== undefined && value !== null,
        );
        body = new URLSearchParams(pairs.map(([key, value]) => [key, String(value)])).toString();
      } else {
        body = JSON.stringify(body);
        if (!Object.keys(headers).some((key) => /^content-type$/i.test(key)))
          headers["Content-Type"] = "application/json";
      }
    }
  }
  const answer = await host.http({
    url: url.trim(),
    method,
    headers,
    ...(body === undefined ? {} : { body: String(body) }),
    ...(bodyBase64 === undefined ? {} : { bodyBase64 }),
  });
  const bytes = base64Bytes(answer.bodyBase64);
  const response = new Response(bytes, {
    status: answer.status,
    statusText: answer.statusText,
    headers: answer.headers,
  });
  Object.assign(response, { url: answer.url });
  if (answer.status < 200 || answer.status >= 300) {
    const text = await response.text();
    let data: unknown = null;
    try {
      data = JSON.parse(text);
    } catch {
      // It isn't JSON; its words are shown instead.
    }
    return { success: false, output: {}, error: problemOf(data, answer.status, text) };
  }
  if (tool.transformResponse) return tool.transformResponse(response, params, {});
  const text = await response.text();
  try {
    return { success: true, output: JSON.parse(text) as Record<string, unknown> };
  } catch {
    return { success: true, output: { content: text } };
  }
}

export async function runTool(
  host: Host,
  module: ServiceModule,
  id: string,
  given: Params,
): Promise<ToolAnswer> {
  const tool = module.tools[id];
  if (!tool) throw new Error("Misty can't do that with this service yet.");
  const params = typed(tool, given);
  const missing = Object.entries(tool.params)
    .filter(([key, schema]) => schema.required && (params[key] === undefined || params[key] === ""))
    .map(([key]) => key);
  if (missing.length) throw new Error(`${missing.join(", ")} is missing.`);
  const own = Object.hasOwn(direct, id) ? direct[id] : undefined;
  if (own) return { success: true, output: await own(params, new Sender(host)) };
  let answer = await call(host, tool, params);
  if (answer.success && tool.postProcess)
    answer = await tool.postProcess(answer, params, (next, nextParams) =>
      runTool(host, module, next, { ...nextParams }),
    );
  return answer;
}

/** Puts a saved account's fields where the actions look for them. */
async function signedIn(host: Host, params: Params): Promise<Params> {
  const id = params.credential;
  if (typeof id !== "string" || !id) return params;
  const { credential: _gone, ...rest } = params;
  return { ...rest, ...(await host.account(id)) };
}

/** Runs a service's block. */
export async function runService(host: Host, type: string, values: Params): Promise<unknown> {
  const module = await host.service(type);
  const { block } = module;
  const inputs: Params = {};
  for (const [key, value] of Object.entries(values))
    if (value !== undefined && value !== null && value !== "") inputs[key] = value;
  for (const field of block.subBlocks) {
    const canonical = field.canonicalParamId;
    if (canonical && inputs[field.id] !== undefined && inputs[canonical] === undefined)
      inputs[canonical] = inputs[field.id];
  }
  if (inputs.credential) inputs.oauthCredential = inputs.credential;
  const id = block.tools.config?.tool?.(inputs) ?? block.tools.access[0]!;
  const ready = parseJsonInputs(module, { ...inputs, ...block.tools.config?.params?.(inputs) });
  delete ready.oauthCredential;
  ready.credential = inputs.credential;
  const answer = await runTool(host, module, id, await signedIn(host, ready));
  if (!answer.success) throw new Error(answer.error || "It didn't work.");
  return answer.output;
}

/** One action of a service as a tool an agent can use. */
export async function serviceTool(
  host: Host,
  type: string,
  operation: string,
  preset: Params,
): Promise<{
  name: string;
  description: string;
  schema: unknown;
  reads: boolean;
  run(input: Params): Promise<unknown>;
}> {
  const module = await host.service(type);
  const values = Object.fromEntries(
    Object.entries({ operation, ...preset }).filter(
      ([, value]) => value !== undefined && value !== "",
    ),
  );
  const id = module.block.tools.config?.tool?.(values) ?? module.block.tools.access[0]!;
  const tool = module.tools[id];
  if (!tool) throw new Error("Misty can't do that with this service yet.");
  const open = Object.entries(tool.params).filter(
    ([key, schema]) =>
      values[key] === undefined &&
      schema.visibility !== "hidden" &&
      schema.visibility !== "user-only",
  );
  return {
    name: id,
    description: tool.description,
    reads: tool.effect === "read",
    schema: {
      type: "object",
      properties: Object.fromEntries(
        open.map(([key, schema]) => [key, { type: schema.type, description: schema.description }]),
      ),
      required: open.filter(([, schema]) => schema.required).map(([key]) => key),
    },
    async run(input) {
      // What the person set stands: the agent only fills in what they left open.
      const allowed = new Set(open.map(([key]) => key));
      const asked = Object.fromEntries(Object.entries(input).filter(([key]) => allowed.has(key)));
      const { operation: _operation, ...set } = values;
      const answer = await runTool(host, module, id, await signedIn(host, { ...asked, ...set }));
      if (!answer.success) throw new Error(answer.error || "It didn't work.");
      return answer.output;
    },
  };
}
