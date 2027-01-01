# @misty/together

Agent chats that several people share: shared workspaces, their queue and questions, and chats shared
to read. It is the only package that may use both `@misty/agent-kit` and `@misty/live`, and it holds
only what joins them. What needs one of them belongs in that one.

```ts
import { createSharedWorkspacesApi } from "@misty/together/sharedWorkspaces";

const workspaces = createSharedWorkspacesApi(async (path) => {
  console.log("The server is asked for", path);
  return { turns: [], has_more: false } as never;
});
await workspaces.turns("garden", "shop", "chat", { after_change: 0 });
```

Save it as `example.ts` in Misty's folder and run
`npx esbuild example.ts --bundle --platform=node --format=esm | node --input-type=module`.

`src/personAndAgent.test.ts` puts a person and an agent in one room.
