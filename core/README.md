# @misty/core

What everything else in Misty builds on: requests to the server, tasks, projects, files, links, Git
and text. It knows nothing about agents (`@misty/agent-kit`) or live rooms (`@misty/live`), and both
of them may use it. It runs in a browser, on a phone and in Node.

Each folder is a subject, and each file is imported by its own path.

```ts
import { readMistyLink } from "@misty/core/links/mistyLink";
import { taskGroups } from "@misty/core/tasks/taskGroups";
import type { SpaceTask } from "@misty/core/tasks/taskTypes";

const task = (id: string, status: string) => ({ id, title: id, status }) as SpaceTask;
const everyone = { teams: [], labels: [], members: [], me: "ana" };

for (const group of taskGroups([task("Dig", "done"), task("Plant", "todo")], "status", everyone))
  console.log(
    group.title,
    group.tasks.map(({ title }) => title),
  );
console.log(readMistyLink("misty://open/invite/abc"));
```

Save it as `example.ts` in Misty's folder and run
`npx esbuild example.ts --bundle --platform=node --format=esm | node --input-type=module`.

`npm run typecheck` fails when a file here imports either SDK.
