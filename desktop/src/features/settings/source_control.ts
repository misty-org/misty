// Keep device defaults separate from private, account-scoped instructions.
import { useDevicePreferences } from "./device-preferences/store";
import { resolveSetting } from "./device-preferences/setting_resolution";

const keys = [
  "writing_style",
  "templates",
  "review_guides",
  "filter",
  "sort",
  "draft",
  "merge",
  "refresh",
] as const;
export function sourceControlValues(raw: unknown) {
  const source = (raw ?? {}) as Record<string, unknown>;
  const { writing_style, filter, sort, merge, refresh } = source;
  return {
    style:
      writing_style === "custom" || writing_style === "conventional_commits"
        ? writing_style
        : "repo_conventions",
    templates: source.templates !== false,
    guides: source.review_guides !== false,
    draft: source.draft === true,
    filter: filter === "closed" || filter === "merged" || filter === "all" ? filter : "open",
    sort: sort === "oldest" || sort === "updated" ? sort : "newest",
    merge: merge === "squash" || merge === "rebase" || merge === "merge" ? merge : "repository",
    refresh:
      refresh === "default" || refresh === "reduced" || refresh === "minimal" ? refresh : "off",
  } as const;
}
export type SourceControl = ReturnType<typeof sourceControlValues>;

const resolved = (state: ReturnType<typeof useDevicePreferences.getState>["state"]) =>
  sourceControlValues(
    state &&
      Object.fromEntries(keys.map((key) => [key, resolveSetting(state, "app.git." + key).value])),
  );

export const useSourceControl = () =>
  resolved(useDevicePreferences((store) => (store.ready ? store.state : null)));

/** The same outside a component, once this computer's settings are read. */
export function readSourceControl() {
  const { ready, state } = useDevicePreferences.getState();
  if (!ready) throw Error("Misty is still starting. Try again in a moment.");
  return resolved(state);
}
