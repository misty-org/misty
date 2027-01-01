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
} from "@api/client/session";
import {
  currentProfile,
  currentWindowId,
  onSpaceWindowSwitch,
  spaceWindow,
  useProfileWindowStore,
} from "@app/windows";
import { useSpacesStore } from "@features/spaces/core";
import { checkoutChanged, useCheckoutUpdates } from "@shared/lib/checkoutUpdates";
import { openExternalLink } from "@shared/platform/openExternalLink";
import { publicationSource, type PublicationOwner } from "./repositoryPublish";

type Props = Pick<PublicationOwner, "account" | "spaceId" | "folder"> & {
  branch: string;
  /** `publish` is left out while this checkout can't be published from here. */
  children(publish?: () => void): ReactNode;
  onClose?(): void;
};

/** Publishing a folder needs a Space the person is in. */
const mayPublish = (state: ReturnType<typeof useSpacesStore.getState>, spaceId: string) =>
  state.snapshotReady &&
  !state.referenceOnly &&
  state.spaces.filter((space) => space.id === spaceId).length === 1;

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
  const { account, spaceId, folder, children } = props;
  const profile = useProfileWindowStore((state) => state.profile.id);
  const windowId = useProfileWindowStore((state) => state.windowId);
  const mine = useSpacesStore((state) => mayPublish(state, spaceId));
  const session = readAPISessionGeneration();
  const current = () => {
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
      mayPublish(useSpacesStore.getState(), spaceId)
    );
  };
  if (!mine || !current()) return children();
  return (
    <PersonalCheckout
      {...props}
      key={JSON.stringify([session, profile, windowId])}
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
