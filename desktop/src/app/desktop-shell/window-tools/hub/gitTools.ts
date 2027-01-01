import { agentAccountId } from "@features/agents";
import { getLocalRepositories } from "@features/build/repositoryRegistry";
import {
  getRepoWorktreePrefix,
  getWorktreeAutoCleanupSettings,
  normalizeRepoKey,
  readyWorktreePrefs,
  setRepoWorktreePrefix,
  updateWorktreeAutoCleanupSettings,
} from "@features/build/worktreePrefs";
import {
  currentInstructionScope,
  maxInstructions,
  readInstructions,
  saveInstructions,
  type InstructionKind,
} from "@features/spaces/code-review/sourceInstructions";
import { readSourceControlTools } from "@features/spaces/code-review/sourceControlTools";
import type { Here } from "@app/desktop-shell/window-tools/windowTools";
import { has, text, type Input } from "./shared";

const scopeOf = ({ buildScope }: Here) => buildScope || agentAccountId() || "local";
const repositories = (scope: string) =>
  getLocalRepositories(scope).filter((repo) => repo.isGit && !repo.hidden);

const INSTRUCTIONS: readonly (readonly [field: string, kind: InstructionKind])[] = [
  ["writingInstructions", "writing"],
  ["guideInstructions", "guide"],
];

export const gitTools = {
  async status(_input: Input, here: Here) {
    const scope = scopeOf(here);
    await readyWorktreePrefs();
    const own = currentInstructionScope();
    const [programs, writing, guide] = await Promise.all([
      readSourceControlTools().catch(() => null),
      own ? readInstructions(own, "writing") : "",
      own ? readInstructions(own, "guide") : "",
    ]);
    const { enabled, inactiveDays } = getWorktreeAutoCleanupSettings(scope);
    return {
      programs: programs ?? "They couldn't be checked. Try again.",
      writingInstructions: writing,
      guideInstructions: guide,
      cleanUp: enabled,
      cleanUpAfterDays: inactiveDays,
      repositories: repositories(scope).map(({ name, path }) => ({
        name,
        path,
        prefix: getRepoWorktreePrefix(scope, path) ?? null,
      })),
      more: "app_settings_get with key app.git, app.worktrees or app.diffs gives the rest.",
    };
  },

  async update(input: Input, here: Here) {
    const written = INSTRUCTIONS.filter(([field]) => has(input, field));
    const cleaning = has(input, "cleanUp") || has(input, "cleanUpAfterDays");
    if (!written.length && !cleaning)
      throw new Error(
        "Say what to change: writingInstructions, guideInstructions, cleanUp or cleanUpAfterDays.",
      );
    const own = currentInstructionScope();
    if (written.length && !own)
      throw new Error("Nobody is signed in to Misty here, so there are no instructions to change.");
    const long = written.find(([field]) => text(input[field]).length > maxInstructions);
    if (long)
      throw new Error(`${long[0]} is too long. Keep it under ${maxInstructions} characters.`);
    for (const [field, kind] of written)
      await saveInstructions(own!, kind, await readInstructions(own!, kind), text(input[field]));
    const scope = scopeOf(here);
    await readyWorktreePrefs();
    if (cleaning)
      updateWorktreeAutoCleanupSettings(scope, {
        ...(has(input, "cleanUp") ? { enabled: input.cleanUp === true } : {}),
        ...(has(input, "cleanUpAfterDays") ? { inactiveDays: Number(input.cleanUpAfterDays) } : {}),
      });
    const { enabled, inactiveDays } = getWorktreeAutoCleanupSettings(scope);
    return {
      updated: [
        ...written.map(([field]) => field),
        ...["cleanUp", "cleanUpAfterDays"].filter((field) => has(input, field)),
      ],
      cleanUp: enabled,
      cleanUpAfterDays: inactiveDays,
    };
  },

  async setPrefix(input: Input, here: Here) {
    const scope = scopeOf(here);
    await readyWorktreePrefs();
    const path = normalizeRepoKey(text(input.path));
    const repo = repositories(scope).find((item) => normalizeRepoKey(item.path) === path);
    if (!repo) throw new Error(`"${path}" isn't a repository in Build. Look with git_status.`);
    setRepoWorktreePrefix(scope, repo.path, has(input, "prefix") ? text(input.prefix) : undefined);
    return {
      repository: repo.name,
      prefix: getRepoWorktreePrefix(scope, repo.path) ?? null,
    };
  },
};
