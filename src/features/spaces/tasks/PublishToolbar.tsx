// T3 Code GitActionsControl.tsx PublishRepositoryDialog integration.
// MIT, Copyright (c) 2026 T3 Tools Inc. See NOTICE.
import { useLayoutEffect, useRef, useState } from "react";
import {
  PublishRepositoryDialog,
  WorkingTreeToolbar,
  type WorkingTreeToolbarProps,
} from "@misty/ui";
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
import { checkoutChanged, useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { useProjectRepositoryStore } from "./project_repository_store";
import { publicationSource, type PublicationOwner } from "./repository_publish";
import type { SpaceProject } from "./task_types";

type Props = Pick<PublicationOwner, "account" | "spaceId" | "folder"> & {
  branch: string;
  project?: SpaceProject;
  toolbar: WorkingTreeToolbarProps;
};

function personal(
  state: ReturnType<typeof useSpacesStore.getState>,
  account: string,
  spaceId: string,
) {
  const matches = state.spaces.filter((space) => space.id === spaceId);
  return (
    state.snapshotReady &&
    !state.referenceOnly &&
    matches.length === 1 &&
    matches[0]?.is_personal === true &&
    matches[0].owner_user_id === account
  );
}

export function PublishToolbar(props: Props) {
  const { account, spaceId, folder, project, toolbar } = props;
  const profile = useProfileWindowStore((state) => state.profile.id);
  const windowId = useProfileWindowStore((state) => state.windowId);
  const mine = useSpacesStore((state) => personal(state, account, spaceId));
  const linked = useProjectRepositoryStore(
    (state) =>
      !project ||
      (state.owns(account, spaceId, profile) && state.byProjectId[project.id] === folder),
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
      personal(useSpacesStore.getState(), account, spaceId) &&
      (!project ||
        (links.generation === generation &&
          links.owns(account, spaceId, profile) &&
          links.byProjectId[project.id] === folder))
    );
  };
  if (!mine || !linked || !current()) return <WorkingTreeToolbar {...toolbar} />;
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
  toolbar,
}: Props & { owner: PublicationOwner; current(): boolean }) {
  const token = useRef<symbol | null>(null);
  const [opened, setOpened] = useState<ReturnType<typeof publicationSource>>();
  const refresh = useRef(false);
  const invalidate = () => {
    token.current = null;
    setOpened(undefined);
  };
  useCheckoutUpdates(owner.folder, invalidate);
  useLayoutEffect(() => {
    const detach = onSpaceWindowSwitch(invalidate);
    window.addEventListener(apiSessionInvalidEvent, invalidate);
    return () => {
      token.current = null;
      detach();
      window.removeEventListener(apiSessionInvalidEvent, invalidate);
    };
  }, []);
  const start = () => {
    if (token.current || !current()) return;
    const instance = Symbol();
    token.current = instance;
    refresh.current = false;
    setOpened(publicationSource(owner, branch, () => token.current === instance && current()));
  };
  return (
    <>
      <WorkingTreeToolbar {...toolbar} onPublish={start} />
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
