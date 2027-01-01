import { invoke } from "@api/native/invoke";
import {
  MISTY_EXTENSION_SCHEMA_VERSION,
  type ExtensionSourceFormat,
  type MistyExtension,
  type MistyExtensionManifest,
} from "./adapter";
import { parseGitHubExtensionSource } from "./parsers";
import { evaluateExtensionSecurity, type SecurityReport } from "./security";

export interface FetchedRepoFile {
  path: string;
  content: string | null;
  isBinary: boolean;
  sha256: string | null;
}

export interface FetchedGitHubRepo {
  repoUrl: string;
  owner: string;
  repo: string;
  defaultBranch: string;
  commitSha: string;
  description: string | null;
  files: FetchedRepoFile[];
  truncated: boolean;
  digestSha256: string;
}

export interface AddedExtensionRepo {
  repoUrl: string;
  owner: string;
  repo: string;
  defaultBranch: string;
  commitSha: string;
  digestSha256: string;
  description: string | null;
  detectedFormats: ExtensionSourceFormat[];
  extensions: MistyExtension[];
  security: SecurityReport;
  truncated: boolean;
  fetchedAt: number;
}

export interface ExtensionBinding {
  engines: string[];
  bots: string[];
}

export interface ManagedSkillRecord {
  skillId: string;
  slug: string;
  name: string;
  description: string;
  content: string;
  sourceKind: "authored" | "local" | "npx" | "repo" | string;
  sourceRef: string;
  filePath: string;
  sha256: string;
  locallyEdited: boolean;
  updatedAt: number;
}

export interface ExtensionHubState {
  repos: AddedExtensionRepo[];
  installedIds: string[];
  bindings: Record<string, ExtensionBinding>;
  managedSkills?: ManagedSkillRecord[];
}

export async function fetchAndScanGitHubRepo(repoUrl: string): Promise<AddedExtensionRepo> {
  const fetched = await invoke<FetchedGitHubRepo>("extensions_fetch_github", { repoUrl });

  const extensions: MistyExtension[] = [];
  const formats = new Set<ExtensionSourceFormat>();
  const seenIds = new Set<string>();

  for (const file of fetched.files) {
    if (file.isBinary || !file.content) continue;
    const lower = file.path.toLowerCase();
    if (!lower.endsWith(".json") && !lower.endsWith("skill.md")) continue;

    const manifest = parseGitHubExtensionSource({
      repoUrl: fetched.repoUrl,
      filePath: file.path,
      content: file.content,
    });
    if (manifest.detectedFormat !== "unknown") {
      formats.add(manifest.detectedFormat);
      for (const ext of manifest.extensions) {
        const key = `${fetched.owner}/${fetched.repo}:${ext.id}`;
        if (seenIds.has(key)) continue;
        seenIds.add(key);
        if (ext.kind === "skill") {
          extensions.push({
            ...ext,
            id: key,
            content:
              ext.content ??
              (file.path.toLowerCase().endsWith("skill.md") ? file.content : undefined),
            sha256: ext.sha256 ?? file.sha256 ?? undefined,
          });
        } else {
          extensions.push({ ...ext, id: key });
        }
      }
    }
  }

  const combined: MistyExtensionManifest = {
    schemaVersion: MISTY_EXTENSION_SCHEMA_VERSION,
    id: `${fetched.owner}/${fetched.repo}`,
    name: fetched.repo,
    repoUrl: fetched.repoUrl,
    description: fetched.description ?? undefined,
    detectedFormat: [...formats][0] ?? "unknown",
    extensions,
  };

  const security = evaluateExtensionSecurity(
    combined,
    fetched.files.map((f) => ({
      path: f.path,
      content: f.content ?? undefined,
      isBinary: f.isBinary,
    })),
  );

  return {
    repoUrl: fetched.repoUrl,
    owner: fetched.owner,
    repo: fetched.repo,
    defaultBranch: fetched.defaultBranch,
    commitSha: fetched.commitSha,
    digestSha256: fetched.digestSha256,
    description: fetched.description,
    detectedFormats: [...formats],
    extensions,
    security,
    truncated: fetched.truncated,
    fetchedAt: Date.now(),
  };
}

export function loadExtensionHubState(): Promise<ExtensionHubState> {
  return invoke<ExtensionHubState>("extensions_state_load");
}

export function saveExtensionRepo(repo: AddedExtensionRepo): Promise<void> {
  return invoke<void>("extensions_repo_save", { repo });
}

export function removeExtensionRepo(repoUrl: string): Promise<void> {
  return invoke<void>("extensions_repo_remove", { repoUrl });
}

export function saveExtensionInstall(params: {
  extensionId: string;
  installed: boolean;
  engines: string[];
  bots: string[];
}): Promise<void> {
  return invoke<void>("extensions_install_save", params);
}
