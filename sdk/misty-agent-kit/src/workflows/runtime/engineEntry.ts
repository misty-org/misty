import "./prelude.ts";
import { Run } from "../engine.ts";
import type { Host, HttpAnswer, ServiceModule } from "../host.ts";
import type { RunRequest, Workflow } from "../types.ts";
import { ask, tell } from "./native.ts";

interface Start extends RunRequest {
  secrets: Record<string, string>;
}

let current: Run | undefined;

/** A short value is no use as a secret, and hiding it would hide ordinary words. */
const shortest = 6;

function hider(secrets: Map<string, string>) {
  return <T>(value: T): T => {
    if (value === undefined) return value;
    let text = JSON.stringify(value);
    if (text === undefined) return value;
    for (const [secret, name] of secrets) {
      const written = JSON.stringify(secret).slice(1, -1);
      if (text.includes(written)) text = text.split(written).join(name);
    }
    return JSON.parse(text) as T;
  };
}

Object.assign(globalThis, {
  __cancel: () => current?.cancel(),
  __start: (body: string) => {
    const { secrets, ...request } = JSON.parse(body) as Start;
    const hidden = new Map<string, string>();
    for (const [name, value] of Object.entries(secrets))
      if (value.length >= shortest) hidden.set(value, `{{${name}}}`);
    const hide = hider(hidden);
    const host: Host = {
      now: () => Date.now(),
      sleep: (ms) => ask("sleep", { ms }),
      http: (sent) => ask<HttpAnswer>("http", sent),
      ask: (question) => ask("ask", question),
      code: (code) => ask("code", code),
      service: (type) => import(`service:${type}`) as Promise<ServiceModule>,
      async account(id) {
        const fields = await ask<{ values: Record<string, string>; secret: string[] }>("account", {
          id,
        });
        for (const name of fields.secret) {
          const value = fields.values[name];
          if (value && value.length >= shortest) hidden.set(value, "{{account}}");
        }
        return fields.values;
      },
      secret: (name) => (Object.hasOwn(secrets, name) ? secrets[name] : undefined),
      hide,
      workflow: (id) => ask<Workflow>("workflow", { id }),
      store: (action, input) => ask("store", { action, input }),
      answer: (key, question) => ask("answer", { key, question }),
      chat: (request) => ask("chat", request),
      bot: (request) => ask("bot", request),
      until: (key, time) => ask("until", { key, time }),
      report: (log) => tell("report", hide(log)),
    };
    const run = new Run(host, request);
    current = run;
    void run.start().then(
      (result) => tell("end", hide(result)),
      (error: unknown) => tell("end", { status: "failed", error: hide(String(error)) }),
    );
  },
});
