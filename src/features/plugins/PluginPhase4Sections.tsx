import { useEffect, useState } from "react";
import { Button, Surface, Text } from "@misty/ui";
import { grantBrowserHost, listBrowserHosts, revokeBrowserHost } from "./browser_scripts";
import { approveEnvRecipe, listEnvRecipeCommands, sha256Hex } from "./env_recipes";
import type { Release } from "./manifest";

export function PluginPhase4Sections({
  release,
  installed,
}: {
  release: Release;
  installed: boolean;
}) {
  const [grantedHosts, setGrantedHosts] = useState<string[]>([]);
  const [approvedRecipes, setApprovedRecipes] = useState<Record<string, boolean>>({});
  const [busyKey, setBusyKey] = useState<string | null>(null);

  const hasRecipes = release.envRecipes.length > 0;
  const hasHosts = release.browserScriptHosts.length > 0;

  useEffect(() => {
    if (!hasHosts) return;
    let active = true;
    void listBrowserHosts(release.key).then((hosts) => {
      if (active) setGrantedHosts(hosts);
    });
    return () => {
      active = false;
    };
  }, [release.key, hasHosts]);

  if (!hasRecipes && !hasHosts) return null;

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-4 px-5 pb-6">
      {hasRecipes && (
        <Surface className="flex flex-col gap-3 p-4">
          <Text as="h2" size="body" weight="semibold" tone="bright">
            Environment recipe commands
          </Text>
          <Text size="meta" tone="muted" wrap>
            Approve verbatim commands before running container or VM lifecycle phases. Approvals are bound to the recipe content hash.
          </Text>
          {release.envRecipes.map(({ path, raw, recipe }) => {
            const cmds = listEnvRecipeCommands(recipe);
            const approved = Boolean(approvedRecipes[recipe.id]);
            return (
              <div key={path} className="flex flex-col gap-2 border-t pt-3">
                <div className="flex items-center justify-between gap-2">
                  <Text size="body" weight="medium">
                    {recipe.name} ({recipe.id})
                  </Text>
                  {installed && (
                    <Button
                      size="sm"
                      disabled={busyKey === recipe.id || approved}
                      onClick={() => {
                        setBusyKey(recipe.id);
                        void sha256Hex(raw)
                          .then((hash) => approveEnvRecipe(release.key, recipe.id, hash))
                          .then((ok) => {
                            if (ok) setApprovedRecipes((prev) => ({ ...prev, [recipe.id]: true }));
                          })
                          .finally(() => setBusyKey(null));
                      }}
                    >
                      {approved ? "Commands approved" : "Approve commands"}
                    </Button>
                  )}
                </div>
                {cmds.map((item) => (
                  <div key={item.phase} className="flex flex-col gap-1">
                    <Text size="meta" tone="muted">
                      {item.phase}
                    </Text>
                    <pre className="select-text whitespace-pre-wrap break-all rounded-md border p-2 text-meta">
                      {item.command}
                    </pre>
                  </div>
                ))}
              </div>
            );
          })}
        </Surface>
      )}
      {hasHosts && (
        <Surface className="flex flex-col gap-3 p-4">
          <Text as="h2" size="body" weight="semibold" tone="bright">
            Browser page script host permissions
          </Text>
          <Text size="meta" tone="muted" wrap>
            Page scripts are disabled in private tabs and only run on hosts you explicitly allow.
          </Text>
          {release.browserScriptHosts.map((pattern) => {
            const allowed = grantedHosts.includes(pattern);
            return (
              <div
                key={pattern}
                className="flex items-center justify-between gap-2 border-t pt-2"
              >
                <Text size="meta" className="break-all">
                  {pattern}
                </Text>
                {installed && (
                  <Button
                    size="sm"
                    variant={allowed ? "quiet" : undefined}
                    disabled={busyKey === pattern}
                    onClick={() => {
                      setBusyKey(pattern);
                      const op = allowed
                        ? revokeBrowserHost(release.key, pattern)
                        : grantBrowserHost(release.key, pattern);
                      void op
                        .then((next) => setGrantedHosts(next))
                        .finally(() => setBusyKey(null));
                    }}
                  >
                    {allowed ? "Revoke host" : "Allow host"}
                  </Button>
                )}
              </div>
            );
          })}
        </Surface>
      )}
    </div>
  );
}
