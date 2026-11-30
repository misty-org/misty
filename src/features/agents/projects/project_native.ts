import { invoke } from "@/native/invoke";

export const projectNative = {
  cloneOf: (spaceId: string, projectId: string) =>
    invoke<string | null>("project_clone_get", { spaceId, projectId }).then((path) => path || null),
  clone: (spaceId: string, projectId: string, repo: string, parentDir: string) =>
    invoke<string>("project_clone", { spaceId, projectId, repo, parentDir }),
  useClone: (spaceId: string, projectId: string, path: string) =>
    invoke<string>("project_clone_set", { spaceId, projectId, path }),
  installSystemGit: () => invoke<void>("git_install_system"),
};
