# @misty/agent-kit

Runs and reads AI agents: their turns, tools, chats, workflows and Bots, and the computers they work
on. It needs only `@misty/core`. For several people in one agent chat, see `@misty/together`.

The model is behind a host you pass in, so this runs without an account or a network:

```ts
import { runAgent } from "@misty/agent-kit/workflows/agent";
import type { Host } from "@misty/agent-kit/workflows/host";

const answers = ['{"tool": "time", "input": {}}', '{"answer": "It is noon."}'];
const host = { ask: async () => ({ text: answers.shift()!, agent: "mine" }) } as Partial<Host>;
const time = { name: "time", description: "Tells the time.", schema: {}, run: async () => "12:00" };

const question = { role: "user", content: "What time is it?" } as const;
const turn = await runAgent(host as Host, { agent: "mine", model: "" }, [question], [time], null);
console.log(turn.content, turn.toolCalls);
```

Save it as `example.ts` in Misty's folder and run
`npx esbuild example.ts --bundle --platform=node --format=esm | node --input-type=module`.

`src/tools` has the tools Misty gives agents (`*_generated.json` is written by `misty-agents`),
`src/turns` reads what an agent did, and `src/workflows` runs workflows.
`npm run typecheck` fails when a file here imports live rooms.
