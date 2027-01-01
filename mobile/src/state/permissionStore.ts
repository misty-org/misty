import type { MemoryPlaceKind } from "@misty/agent-kit/memory/memoryTypes";
import { givesMore, isSpacePage, pageWords, type PageRules, type Permit, type RulePage } from "@misty/live/permissions/pageRules";
import { createPermissionsApi, DOMAIN_PERMISSIONS, permissionsSignPayload } from "@misty/live/permissions/permissionsApi";
import { create } from "zustand";
import { ownerServer } from "./ownerServer";
import { signQuietly, signWithPresence } from "./presenceLock";
import { reasonOf } from "./reason";

const permissionsApi = createPermissionsApi(ownerServer);

type PermissionState = {
  /** The permits of each Space by its ID, and the person's own under "". */
  permits: Record<string, Permit[]>;
  /** Why some couldn't be read, by the same. */
  problems: Record<string, string>;
  /** Why the last change didn't go through. */
  refused?: string;
  load: (spaceId: string) => Promise<void>;
  /** Shows a change at once and saves it. When it can't be saved, the page goes back to how it was. */
  change: (spaceId: string, page: RulePage, edit: (rules: PageRules) => PageRules) => Promise<void>;
  remember: (spaceId: string, kind: MemoryPlaceKind, placeId: string, on: boolean) => Promise<void>;
};

/** Signs the person's own rules, so any of their computers can tell who wrote them. Only looser ones ask for their face, finger or code. */
async function saveMine({ page, revision, rules: before }: Permit, rules: PageRules) {
  const next = revision + 1;
  const payload = permissionsSignPayload(page, next, rules);
  const signed = await (givesMore(before, rules)
    ? signWithPresence(DOMAIN_PERMISSIONS, payload, next, `Change what your agents can do in ${pageWords[page].name}`)
    : signQuietly(DOMAIN_PERMISSIONS, payload, next));
  return permissionsApi.changeMine(page, { revision, rules, signature: signed.signature, signed_by_device_id: signed.signerDeviceId });
}

let saving: Promise<unknown> = Promise.resolve();
/** One at a time, so each change builds on the revision the last one made and no reading undoes one. */
function inTurn(work: () => Promise<void>): Promise<void> {
  const mine = saving.then(work, work);
  saving = mine;
  return mine;
}

/** What agents may do on each page. It is read again each time, because the server follows it and not this phone. */
export const usePermissions = create<PermissionState>((set, get) => {
  const put = (spaceId: string, permit: Permit) =>
    set(({ permits }) => ({ permits: { ...permits, [spaceId]: (permits[spaceId] ?? []).map((item) => (item.page === permit.page ? permit : item)) } }));
  const read = async (spaceId: string) => {
    const { [spaceId]: _, ...problems } = get().problems;
    try {
      const permits = await (spaceId ? permissionsApi.ofSpace(spaceId) : permissionsApi.mine());
      set((state) => ({ permits: { ...state.permits, [spaceId]: permits }, problems }));
    } catch (reason) {
      set({ problems: { ...problems, [spaceId]: reasonOf(reason) } });
    }
  };
  return {
    permits: {},
    problems: {},
    load: (spaceId) => inTurn(() => read(spaceId)),
    change: (spaceId, page, edit) =>
      inTurn(async () => {
        const before = get().permits[spaceId]?.find((item) => item.page === page);
        if (!before) return;
        const rules = edit(before.rules);
        put(spaceId, { ...before, rules });
        set({ refused: undefined });
        try {
          put(spaceId, spaceId && isSpacePage(page) ? await permissionsApi.changeSpace(spaceId, page, before.revision, rules) : await saveMine(before, rules));
        } catch (reason) {
          put(spaceId, before);
          set({ refused: reasonOf(reason) });
          await read(spaceId);
        }
      }),
    remember: (spaceId, kind, placeId, on) => {
      const show = (remember: boolean) =>
        set(({ permits }) => ({
          permits: {
            ...permits,
            [spaceId]: (permits[spaceId] ?? []).map((permit) => ({
              ...permit,
              places: permit.places.map((place) => (place.kind === kind && place.id === placeId ? { ...place, remember } : place)),
            })),
          },
        }));
      show(on);
      set({ refused: undefined });
      return inTurn(() =>
        permissionsApi.remember(spaceId, kind, placeId, on).catch((reason: unknown) => {
          show(!on);
          set({ refused: reasonOf(reason) });
        }),
      );
    },
  };
});

/** Reads the permits again that were read before: a Space's, or all of them. */
export async function reloadPermissions(spaceId?: string) {
  const { permits, load } = usePermissions.getState();
  await Promise.all(Object.keys(permits).filter((id) => spaceId === undefined || id === spaceId).map(load));
}
