import { useCallback, useEffect, useRef, useState } from "react";
import { notify } from "@misty/ui";
import {
  DOMAIN_PERMISSIONS,
  permissionsSignPayload,
  permissionsTopic,
} from "@misty/work/permissions/permissions_api";
import {
  givesMore,
  isSpacePage,
  pageWords,
  type PageRules,
  type PermissionDocument,
  type RulePage,
} from "@misty/work/permissions/page_rules";
import type { MemoryPlaceKind } from "@misty/work/memory/memory_types";
import { subscribeAccountEvents } from "@/api/account_events";
import { onRealtimeOpen } from "@/api/realtime/realtime_extras";
import { useAuth } from "@/features/account";
import { signDeviceRecordWithBiometrics } from "@/shared/lib/agent_control_port";
import { errorText } from "@/shared/lib/format";
import { permissionsAPI } from "./permissions_api";

/** Dispatched when a Space's permission documents change in realtime. */
export const spacePermissionsEvent = "misty:space-permissions";

/** Signs the owner's own rules here, so any of their computers can tell that they wrote them. */
async function saveMine(accountId: string, before: PermissionDocument, rules: PageRules) {
  const revision = before.revision + 1;
  const signed = await signDeviceRecordWithBiometrics({
    accountId,
    domain: DOMAIN_PERMISSIONS,
    payloadJson: permissionsSignPayload(before.page, revision, rules),
    version: revision,
    reason: `Change what your agents can do in ${pageWords[before.page].name}`,
    requireBiometric: givesMore(before.rules, rules),
  });
  return permissionsAPI.changeMine(before.page, {
    revision: before.revision,
    rules,
    signature: signed.signature,
    signed_by_device_id: signed.signerDeviceId,
  });
}

/**
 * What agents may do on each page of a Space, or on every page when `spaceId` is empty (the
 * owner's own rules). Changes save themselves and stay current with realtime updates.
 */
export function usePermissionDocuments(spaceId: string, wanted = true, contextSpaceId = "") {
  const { user } = useAuth();
  const accountId = user?.id ?? "";
  const [documents, setDocuments] = useState<PermissionDocument[]>();
  const [problem, setProblem] = useState("");
  const latest = useRef<PermissionDocument[]>(undefined);
  latest.current = documents;
  // One change is sent at a time, so each builds on the revision the last one made.
  const saving = useRef<Promise<void>>(Promise.resolve());
  const watchSpaceId = spaceId || contextSpaceId;

  const load = useCallback(() => {
    setProblem("");
    return (
      spaceId ? permissionsAPI.ofSpace(spaceId) : permissionsAPI.mine(contextSpaceId || undefined)
    ).then(setDocuments, (reason: unknown) => setProblem(errorText(reason)));
  }, [contextSpaceId, spaceId]);
  useEffect(() => {
    setDocuments(undefined);
    if (wanted) void load();
  }, [load, wanted]);

  useEffect(() => {
    if (!wanted) return;
    const reload = () => void load();
    const onSpaceEvent = (raw: Event) => {
      const detail = (raw as CustomEvent<{ space_id?: string }>).detail;
      if (!watchSpaceId || !detail?.space_id || detail.space_id === watchSpaceId) reload();
    };
    const stopAccount =
      !spaceId && accountId
        ? subscribeAccountEvents(accountId, ({ topic }) => {
            if (topic === permissionsTopic || topic === "reset") reload();
          })
        : () => {};
    if (watchSpaceId) window.addEventListener(spacePermissionsEvent, onSpaceEvent);
    const stopRealtime = watchSpaceId ? onRealtimeOpen(reload) : () => {};
    return () => {
      stopAccount();
      if (watchSpaceId) window.removeEventListener(spacePermissionsEvent, onSpaceEvent);
      stopRealtime();
    };
  }, [accountId, load, spaceId, wanted, watchSpaceId]);

  const put = (next: PermissionDocument) => {
    const all = latest.current?.map((item) => (item.page === next.page ? next : item));
    latest.current = all;
    setDocuments(all);
  };

  const change = (page: RulePage, edit: (rules: PageRules) => PageRules) => {
    saving.current = saving.current.then(async () => {
      const before = latest.current?.find((item) => item.page === page);
      if (!before) return;
      const rules = edit(before.rules);
      put({ ...before, rules });
      try {
        put(
          spaceId && isSpacePage(page)
            ? await permissionsAPI.changeSpace(spaceId, page, before.revision, rules)
            : await saveMine(accountId, before, rules),
        );
      } catch (reason) {
        put(before);
        notify({ message: errorText(reason), tone: "error" });
        await load();
      }
    });
  };

  const remember = (kind: MemoryPlaceKind, id: string, on: boolean) => {
    const targetSpace = spaceId || contextSpaceId;
    if (!targetSpace) return;
    const show = (value: boolean) =>
      setDocuments((now) =>
        now?.map((document) => ({
          ...document,
          places: document.places.map((place) =>
            place.kind === kind && place.id === id ? { ...place, remember: value } : place,
          ),
        })),
      );
    show(on);
    void permissionsAPI.remember(targetSpace, kind, id, on).catch((reason: unknown) => {
      show(!on);
      notify({ message: errorText(reason), tone: "error" });
    });
  };
  return { documents, problem, load, change, remember };
}

export type PermissionDocuments = ReturnType<typeof usePermissionDocuments>;
