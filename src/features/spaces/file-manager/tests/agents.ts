import { vi } from "vitest";

export const filesAPI = {
  listDir: vi.fn(async (_path: string) => [] as unknown[]),
  readFile: vi.fn(),
  createDir: vi.fn(async () => undefined),
  createFile: vi.fn(async () => undefined),
  rename: vi.fn(async () => undefined),
  trash: vi.fn(async () => undefined),
  duplicate: vi.fn(async (path: string) => ({ path: `${path} copy`, isDir: false })),
  paste: vi.fn(async () => ({ path: "", isDir: false })),
  pasteClipboard: vi.fn(async () => ({
    created: [] as { path: string; isDir: boolean }[],
    failed: [] as string[],
  })),
  clipboardSetFiles: vi.fn(async () => null),
  reveal: vi.fn(async () => undefined),
};

export const imageFileUrl = (path: string, version?: number) => `misty-file://${path}?v=${version}`;

export function resetAgents() {
  for (const fn of Object.values(filesAPI)) fn.mockClear();
}

export const usePersonalAgentsStore = Object.assign(
  (selector: (state: { agents: { id: string; name: string; enabled: boolean }[] }) => unknown) =>
    selector({ agents: [{ id: "a1", name: "Scout", enabled: true }] }),
  {
    getState: () => ({
      agents: [{ id: "a1", name: "Scout", enabled: true }],
      load: async () => undefined,
    }),
  },
);

export const useAgentAccountId = () => "acct";
export const useProjectFolders = () => [{ path: "/Users/me/code/site" }];
export const folderName = (path: string) => path.split("/").pop() ?? path;
