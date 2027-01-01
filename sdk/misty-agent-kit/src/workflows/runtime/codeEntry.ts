import "./prelude.ts";
import { tell } from "./native.ts";

// The code of a Function block. It gets the values it refers to and may use `fetch`, and nothing else.
type Body = (...values: unknown[]) => Promise<unknown>;
const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor as new (
  ...parts: string[]
) => Body;

Object.assign(globalThis, {
  __start: (body: string) => {
    const { code, values } = JSON.parse(body) as { code: string; values: Record<string, unknown> };
    const names = Object.keys(values);
    const words = (error: unknown) => {
      const line = /<anonymous>:(\d+)/.exec((error as Error)?.stack ?? "")?.[1];
      const said =
        error instanceof Error
          ? `${error.name === "Error" ? "" : `${error.name}: `}${error.message}`
          : String(error);
      return line ? `${said} (line ${Math.max(1, Number(line) - 2)})` : said;
    };
    void (async () => {
      const run = new AsyncFunction(...names, `${code}\n`);
      return run(...names.map((name) => values[name]));
    })().then(
      (result) => {
        let written: unknown = result;
        try {
          written = result === undefined ? null : JSON.parse(JSON.stringify(result) ?? "null");
        } catch {
          tell("end", { error: "What it returned can't be written as JSON." });
          return;
        }
        tell("end", { result: written });
      },
      (error: unknown) => tell("end", { error: words(error) }),
    );
  },
});
