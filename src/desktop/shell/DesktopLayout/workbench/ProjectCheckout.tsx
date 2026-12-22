// T3 Code CommandPalette clone flow and ProjectPinButton, 3230a8a3
// (MIT © 2026 T3 Tools Inc.). See NOTICE.
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { ExternalLink, FolderGit2, FolderOpen, LayoutDashboard, History } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  MenuItem,
  PaneLoading,
  Text,
  notify,
  type WorkbenchRow,
} from "@misty/ui";
import {
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { navigationKey, useNavigationOwner } from "@/desktop/shell/DesktopLayout/shell_modes";
import { currentProfile, currentWindowId, spaceWindow } from "@/features/app-windows";
import {
  useProjectRepositoryStore,
  useSpacesStore,
  type Space,
  type SpaceProject,
} from "@/features/spaces";
import { registerShortcutSurface, useShortcutLabel } from "@/features/shortcuts";
import { invoke } from "@/native/invoke";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { projectRemote } from "@/shared/lib/project_remote";
import { ProjectSessionImport } from "@/features/agents/ProjectSessionImport";
export { projectRemote };
import { requestWorkspace } from "./workspaces/catalog";
import { revealWorktree, type LinkedRepository } from "./worktrees";

export interface ProjectControls {
  pin?: WorkbenchRow["projectPin"];
  actions?: ReactNode;
}

// T3 client-runtime operations/projects.ts. For an unlinked Personal project
// show the expansion of owner/name before a person approves the network call.
const REPOSITORY_SHORTHAND = /^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})\/[A-Za-z0-9._-]+(?:\.git)?$/;
function normalizePastedCloneUrl(input: string) {
  const trimmed = input.trim();
  if (!REPOSITORY_SHORTHAND.test(trimmed)) return trimmed;
  return "https://github.com/" + trimmed + (trimmed.endsWith(".git") ? "" : ".git");
}

type Review = {
  title: string;
  session?: { folder: string; remoteKey: string };
  remote: string;
  owner: { account: string; profile: string; windowId: string; spaceId: string };
  projectId: string;
  current(): boolean;
};

function CheckoutReview({ review, close }: { review: Review; close(): void }) {
  const [input, setUrl] = useState(review.remote);
  const url = review.remote || normalizePastedCloneUrl(input);
  const remote = projectRemote(url);
  const [pending, setPending] = useState<"locate" | "clone">();
  const [error, setError] = useState("");
  const busy = useRef(false);
  const mounted = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  async function pick(existing: boolean) {
    if (!remote || busy.current || !mounted.current) return;
    if (!review.current()) {
      setError("The project changed. Reopen it in the original Space.");
      return;
    }
    const { account, ...window } = review.owner;
    busy.current = true;
    setPending(existing ? "locate" : "clone");
    setError("");
    try {
      // Omit the legacy top-level URL. Older hosts must refuse this request.
      const result = await invoke<{ path: string; remoteKey: string } | null>("repository_clone", {
        account,
        workbench: { ...window, url, existing },
      });
      if (!mounted.current || !result) return;
      if (
        !review.current() ||
        result.remoteKey !== remote.key ||
        typeof result.path !== "string" ||
        !useProjectRepositoryStore.getState().linkIfFree(review.projectId, result.path)
      ) {
        setError("The project or checkout changed. Check your folders before trying again.");
        return;
      }
      close();
      notify({
        message: existing ? "Checkout linked to this project." : "Repository cloned and linked.",
      });
    } catch {
      if (mounted.current)
        setError(
          existing
            ? "Couldn’t link the folder. Choose this repository’s top folder and check the active account."
            : "Couldn’t clone. Check Git access and choose a new destination, or locate an existing linked copy.",
        );
    } finally {
      busy.current = false;
      if (mounted.current) setPending(undefined);
    }
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !busy.current) close();
      }}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Connect a checkout</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid min-w-0 gap-3">
          <Text wrap weight="medium" className="wrap-anywhere">
            {review.title}
          </Text>
          {review.remote ? (
            <Text wrap className="select-text wrap-anywhere">
              {review.remote}
            </Text>
          ) : (
            <Field label="GitHub or GitLab repository">
              <Input
                autoFocus
                aria-label="Repository URL"
                spellCheck={false}
                autoComplete="off"
                value={input}
                placeholder="owner/repository or Git URL"
                disabled={!!pending}
                onChange={(event) => {
                  setUrl(event.target.value);
                  setError("");
                }}
              />
            </Field>
          )}
          {remote && input !== url && (
            <Text wrap className="wrap-anywhere">
              {url}
            </Text>
          )}
          <Text tone="muted" wrap>
            {remote
              ? "Clone creates a folder named " +
                remote.leaf +
                " under the folder you choose. Locate uses a matching checkout already on this computer."
              : "Enter GitHub owner/name or an HTTPS or Git SSH address without a password, token or query."}
          </Text>
          <Text wrap>
            Linking gives Misty access to the checkout and its Git history for this account. The
            project link stays on this device. Agents still need their usual permissions.
          </Text>
          {pending && (
            <PaneLoading
              inline
              label={pending === "locate" ? "Checking checkout" : "Cloning repository"}
            />
          )}
          {error && (
            <Text role="alert" tone="danger" wrap>
              {error}
            </Text>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={!!pending} onClick={close}>
            Cancel
          </Button>
          <Button disabled={!!pending || !remote} onClick={() => void pick(true)}>
            Locate checkout
          </Button>
          <Button
            variant="primary"
            disabled={!!pending || !remote}
            onClick={() => void pick(false)}
          >
            Clone repository
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function useProjectControls(
  scope: string,
  space: Space | undefined,
  projects: readonly SpaceProject[],
  desktop: boolean,
) {
  const { account, profile, windowId } = useNavigationOwner();
  const spaceId = space?.id ?? "";
  const shortcut = useShortcutLabel("thread.pin");
  const [review, setReview] = useState<Review>();
  const generation = useProjectRepositoryStore((state) => state.generation);
  const ready = useSpacesStore((state) => state.snapshotReady && !state.referenceOnly);
  const session = readAPISessionGeneration();
  const live = useRef<readonly SpaceProject[]>([]);
  useLayoutEffect(() => {
    live.current = projects;
    return () => {
      live.current = [];
    };
  }, [projects]);

  function row(project: SpaceProject, repo?: LinkedRepository): ProjectControls {
    if (!ready || !spaceId || !account || !projects.includes(project)) return {};
    const url = project.repository_url ?? "";
    const remote = projectRemote(url);
    const mine =
      space?.is_personal && space.owner_user_id === account && project.owner_user_id === account;
    const current = () => {
      const state = useProjectRepositoryStore.getState();
      const spaces = useSpacesStore.getState();
      const source = spaces.spaces.find((item) => item.id === spaceId);
      const found = live.current.filter((item) => item.id === project.id);
      return (
        !!source &&
        spaces.snapshotReady &&
        !spaces.referenceOnly &&
        (!source.is_personal || source.owner_user_id === account) &&
        source.is_personal === space?.is_personal &&
        session === readAPISessionGeneration() &&
        readAPIAccountId() === account &&
        !isAPISignedOut() &&
        !isAPISessionTransitioning() &&
        navigationKey(account, currentProfile().id, currentWindowId(), spaceWindow().spaceId) ===
          scope &&
        found.length === 1 &&
        found[0].space_id === spaceId &&
        !found[0].archived_at &&
        found[0].revision === project.revision &&
        found[0].repository_url === project.repository_url &&
        found[0].owner_user_id === project.owner_user_id &&
        state.generation === generation &&
        state.owns(account, spaceId, profile) &&
        state.byProjectId[project.id] === repo?.path
      );
    };
    return {
      pin: {
        shortcut,
        bind(node, toggle) {
          return registerShortcutSurface(node, {
            scope: "tool:threads",
            actions: new Map([
              [
                "thread.pin",
                (event) => {
                  if (
                    event.target === node &&
                    node.ownerDocument.activeElement === node &&
                    current()
                  )
                    toggle();
                },
              ],
            ]),
          });
        },
      },
      actions: (
        <>
          {desktop && mine && !repo && (!url || remote) && (
            <MenuItem
              icon={FolderGit2}
              label="Clone or link repository"
              onSelect={() => {
                if (current())
                  setReview({
                    projectId: project.id,
                    title: project.name,
                    remote: url,
                    owner: { account, profile, windowId, spaceId },
                    current,
                  });
              }}
            />
          )}
          {desktop && mine && repo && repo.id === project.id && remote && (
            <MenuItem
              icon={History}
              label="Import CLI sessions"
              onSelect={() => {
                if (current())
                  setReview({
                    projectId: project.id,
                    title: project.name,
                    remote: url,
                    owner: { account, profile, windowId, spaceId },
                    current,
                    session: { folder: repo.path, remoteKey: remote.key },
                  });
              }}
            />
          )}
          {desktop && repo && (
            <>
              <MenuItem
                icon={LayoutDashboard}
                label="New workspace here"
                onSelect={() => {
                  if (current())
                    requestWorkspace.run(scope, {
                      kind: "new",
                      projectId: project.id,
                      folder: repo.path,
                    });
                }}
              />
              <MenuItem
                icon={FolderOpen}
                label="Show in folder"
                onSelect={() => {
                  if (current())
                    void revealWorktree(account, repo.path).catch(() => {
                      if (current())
                        notify({ message: "Couldn’t show this checkout.", tone: "error" });
                    });
                }}
              />
            </>
          )}
          {remote && (
            <MenuItem
              icon={ExternalLink}
              label={"Open on " + remote.host}
              onSelect={() => {
                if (current())
                  void openExternalLink(remote.web).catch(() => {
                    if (current())
                      notify({ message: "Couldn’t open this repository.", tone: "error" });
                  });
              }}
            />
          )}
        </>
      ),
    };
  }
  const valid =
    review &&
    projects.some(
      (project) =>
        project.id === review.projectId &&
        project.owner_user_id === account &&
        (project.repository_url ?? "") === review.remote &&
        !project.archived_at,
    );
  return {
    row,
    dialog:
      review &&
      valid &&
      ready &&
      space?.is_personal &&
      space.owner_user_id === account &&
      review.owner.spaceId === spaceId ? (
        review.session ? (
          <ProjectSessionImport
            access={{
              checkout: { ...review.owner, ...review.session },
              name: review.title,
              project: review.projectId,
              current: review.current,
            }}
            close={() => setReview(undefined)}
          />
        ) : (
          <CheckoutReview review={review} close={() => setReview(undefined)} />
        )
      ) : null,
  };
}
