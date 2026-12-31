import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import {
  PublishRepositoryDialog,
  WorkingTreeToolbar,
  notify,
  type WorkingTreeToolbarProps,
} from "@misty-ui/desktop";
import {
  apiSessionInvalidEvent,
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import {
  currentProfile,
  currentWindowId,
  onSpaceWindowSwitch,
  spaceWindow,
  useProfileWindowStore,
} from "@/features/app-windows";
import { useSpacesStore } from "@/features/spaces/core";
import { checkoutChanged, useCheckoutUpdates } from "@/shared/lib/checkoutUpdates";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { useProjectRepositoryStore } from "./projectRepositoryStore";
import { publicationSource, type PublicationOwner } from "./repositoryPublish";
import type { SpaceTeam } from "@misty/work/tasks/taskTypes";

type Props = Pick<PublicationOwner, "account" | "spaceId" | "folder"> & {
  branch: string;
  team?: SpaceTeam;
  /** `publish` is left out while this checkout can't be published from here. */
  children(publish?: () => void): ReactNode;
  onClose?(): void;
};

/** A team's repository is its Space owner's to publish. A person's own folder only needs a Space they are in. */
function mayPublish(
  state: ReturnType<typeof useSpacesStore.getState>,
  account: string,
  spaceId: string,
  team?: SpaceTeam,
) {
  const matches = state.spaces.filter((space) => space.id === spaceId);
  return (
    state.snapshotReady &&
    !state.referenceOnly &&
    matches.length === 1 &&
    (!team || matches[0].owner_user_id === account)
  );
}

export function PublishToolbar({
  toolbar,
  ...props
}: Omit<Props, "children" | "onClose"> & { toolbar: WorkingTreeToolbarProps }) {
  return (
    <PublishCheckout {...props}>
      {(publish) => <WorkingTreeToolbar {...toolbar} onPublish={publish} />}
    </PublishCheckout>
  );
}

/** Opens publishing right away, for a menu that isn't part of the toolbar. */
export function PublishRepositoryNow(
  props: Pick<Props, "account" | "spaceId" | "folder" | "branch"> & { onClose(): void },
) {
  return (
    <PublishCheckout {...props}>
      {(publish) => <PublishOnOpen publish={publish} onClose={props.onClose} />}
    </PublishCheckout>
  );
}

function PublishOnOpen({ publish, onClose }: { publish?: () => void; onClose(): void }) {
  useEffect(() => {
    if (publish) publish();
    else {
      notify({ message: "Connect to Misty, then publish again." });
      onClose();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once, when it opens
  }, []);
  return null;
}

function PublishCheckout(props: Props) {
  const { account, spaceId, folder, team, children } = props;
  const profile = useProfileWindowStore((state) => state.profile.id);
  const windowId = useProfileWindowStore((state) => state.windowId);
  const mine = useSpacesStore((state) => mayPublish(state, account, spaceId, team));
  const linked = useProjectRepositoryStore(
    (state) =>
      !team || (state.owns(account, spaceId, profile) && state.byProjectId[team.id] === folder),
  );
  const generation = useProjectRepositoryStore((state) => state.generation);
  const session = readAPISessionGeneration();
  const current = () => {
    const links = useProjectRepositoryStore.getState();
    return (
      !!profile &&
      !!windowId &&
      windowId === currentWindowId() &&
      currentProfile().id === profile &&
      spaceWindow().spaceId === spaceId &&
      readAPIAccountId() === account &&
      !isAPISessionTransitioning() &&
      !isAPISignedOut() &&
      session === readAPISessionGeneration() &&
      mayPublish(useSpacesStore.getState(), account, spaceId, team) &&
      (!team ||
        (links.generation === generation &&
          links.owns(account, spaceId, profile) &&
          links.byProjectId[team.id] === folder))
    );
  };
  if (!mine || !linked || !current()) return children();
  return (
    <PersonalCheckout
      {...props}
      key={JSON.stringify([session, profile, windowId, generation])}
      owner={{ account, spaceId, folder, profile, windowId }}
      current={current}
    />
  );
}

function PersonalCheckout({
  owner,
  current,
  branch,
  children,
  onClose,
}: Props & { owner: PublicationOwner; current(): boolean }) {
  const token = useRef<symbol | null>(null);
  const [opened, setOpened] = useState<ReturnType<typeof publicationSource>>();
  const refresh = useRef(false);
  const latestClose = useRef(onClose);
  useLayoutEffect(() => {
    latestClose.current = onClose;
  });
  const invalidate = useCallback(() => {
    token.current = null;
    setOpened(undefined);
    latestClose.current?.();
  }, []);
  useCheckoutUpdates(owner.folder, invalidate);
  useLayoutEffect(() => {
    const detach = onSpaceWindowSwitch(invalidate);
    window.addEventListener(apiSessionInvalidEvent, invalidate);
    return () => {
      token.current = null;
      detach();
      window.removeEventListener(apiSessionInvalidEvent, invalidate);
    };
  }, [invalidate]);
  const start = () => {
    if (token.current || !current()) return;
    const instance = Symbol();
    token.current = instance;
    refresh.current = false;
    setOpened(publicationSource(owner, branch, () => token.current === instance && current()));
  };
  return (
    <>
      {children(start)}
      {opened && (
        <PublishRepositoryDialog
          folder={owner.folder}
          onCheck={opened.check}
          onPublish={(review) => {
            refresh.current = true;
            return opened.publish(review);
          }}
          onOpen={(url) => {
            if (token.current && current()) void openExternalLink(url);
          }}
          onClose={() => {
            invalidate();
            if (refresh.current && current()) checkoutChanged(owner.folder);
          }}
        />
      )}
    </>
  );
}
