import { useEffect, useState } from "react";
import type { GitBranchCatalog } from "@misty-ui/desktop";
import { filesAPI, type FileIndexEntry } from "@/features/agents/context-panel/files/filesApi";
import {
  repositoryForgeAPI,
  type ForgeIssue,
  type ForgePullRequest,
  type GitCommitItem,
} from "@/features/agents/context-panel/repositoryForgeApi";
import { agentAccountId } from "@/features/agents/personal/agentAccount";
import { invoke } from "@/native/invoke";
import type { AtMentionArtifact } from "./atMentionReferences";

interface LibraryArtifactRow {
  id: string;
  space_id: string;
  name: string;
  notebook?: boolean;
  page_id?: string;
  trashed_at?: string;
}

export interface RepoData {
  files: FileIndexEntry[];
  branches: GitBranchCatalog | null;
  commits: GitCommitItem[];
  prs: ForgePullRequest[];
  issues: ForgeIssue[];
}

const EMPTY_REPO: RepoData = { files: [], branches: null, commits: [], prs: [], issues: [] };
const NO_ARTIFACTS: readonly AtMentionArtifact[] = [];
const FOLDER_CACHE_TTL_MS = 60_000,
  FORGE_CACHE_TTL_MS = 120_000;

const folderCache = new Map<
  string,
  {
    at: number;
    files: FileIndexEntry[];
    branches: GitBranchCatalog | null;
    commits: GitCommitItem[];
  }
>();
const forgeCache = new Map<string, { at: number; prs: ForgePullRequest[]; issues: ForgeIssue[] }>();

/** The folder's files, branches, commits, pull requests and issues, read while the menu is open. */
export function useMentionRepo(folder: string, isOpen: boolean): RepoData {
  const [repo, setRepo] = useState<RepoData>(EMPTY_REPO);
  useEffect(() => setRepo(EMPTY_REPO), [folder]);
  useEffect(() => {
    if (!isOpen || !folder) return;
    let cancelled = false;
    const now = Date.now();
    const cachedFolder = folderCache.get(folder);
    if (cachedFolder && now - cachedFolder.at < FOLDER_CACHE_TTL_MS) {
      setRepo((cur) => ({
        ...cur,
        files: cachedFolder.files,
        branches: cachedFolder.branches,
        commits: cachedFolder.commits,
      }));
    } else {
      void Promise.all([
        filesAPI.fileIndex(folder).catch((): FileIndexEntry[] => []),
        repositoryForgeAPI.branches(folder, agentAccountId()).catch(() => null),
        repositoryForgeAPI.commits(folder, 20).catch((): GitCommitItem[] => []),
      ]).then(([files, branches, commits]) => {
        if (cancelled) return;
        folderCache.set(folder, { at: Date.now(), files, branches, commits });
        setRepo((cur) => ({ ...cur, files, branches, commits }));
      });
    }
    const cachedForge = forgeCache.get(folder);
    if (cachedForge && now - cachedForge.at < FORGE_CACHE_TTL_MS) {
      setRepo((cur) => ({ ...cur, prs: cachedForge.prs, issues: cachedForge.issues }));
    } else {
      void Promise.all([
        repositoryForgeAPI.pullRequests(folder, "open").catch((): ForgePullRequest[] => []),
        repositoryForgeAPI.issues(folder, "open").catch((): ForgeIssue[] => []),
      ]).then(([prs, issues]) => {
        if (cancelled) return;
        forgeCache.set(folder, { at: Date.now(), prs, issues });
        setRepo((cur) => ({ ...cur, prs, issues }));
      });
    }
    return () => {
      cancelled = true;
    };
  }, [folder, isOpen]);
  return repo;
}

/** The Library artifacts of a Space: the ones given, or its own, read while the menu is open. */
export function useMentionArtifacts(
  spaceId: string,
  isOpen: boolean,
  providedArtifacts: readonly AtMentionArtifact[] | undefined,
): readonly AtMentionArtifact[] {
  const [loadedArtifacts, setLoadedArtifacts] =
    useState<readonly AtMentionArtifact[]>(NO_ARTIFACTS);
  useEffect(() => setLoadedArtifacts(NO_ARTIFACTS), [spaceId]);
  useEffect(() => {
    if (!isOpen || !spaceId || providedArtifacts) return;
    let cancelled = false;
    void invoke<LibraryArtifactRow[]>("project_artifacts_list", { spaceId })
      .then((rows) => {
        if (cancelled || !Array.isArray(rows)) return;
        setLoadedArtifacts(
          rows
            .filter((row) => !row.trashed_at && !row.page_id && row.name)
            .map((row) => ({
              id: row.id,
              name: row.name,
              spaceId: row.space_id || spaceId,
              notebook: row.notebook,
            })),
        );
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [isOpen, providedArtifacts, spaceId]);
  return spaceId ? (providedArtifacts ?? loadedArtifacts) : NO_ARTIFACTS;
}
