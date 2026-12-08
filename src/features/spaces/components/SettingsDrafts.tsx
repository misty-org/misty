import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { SaveChangesBar } from "@/features/settings/components/SettingsSaveBar";

type Draft = { save(): Promise<unknown>; discard(): void };

type Drafts = {
  set(id: string, draft: Draft | null): void;
  saveAll(): Promise<unknown>;
};

const DraftsContext = createContext<Drafts | null>(null);

export function useSettingsDraft(options: {
  id: string;
  value: string;
  onSave(next: string): Promise<unknown>;
}) {
  const { id, value } = options;
  const drafts = useContext(DraftsContext);
  const [draft, setDraft] = useState<string | null>(null);
  const onSave = useRef(options.onSave);
  onSave.current = options.onSave;
  const dirty = draft !== null && draft.trim() !== value;

  useEffect(() => {
    if (!drafts) return;
    if (!dirty || draft === null) {
      drafts.set(id, null);
      return;
    }
    const next = draft.trim();
    drafts.set(id, {
      save: () => (next ? onSave.current(next) : Promise.resolve()).then(() => setDraft(null)),
      discard: () => setDraft(null),
    });
  }, [drafts, id, dirty, draft]);

  useEffect(() => () => drafts?.set(id, null), [drafts, id]);

  return {
    value: draft ?? value,
    change: (next: string) => setDraft(next),
    submit: () => void drafts?.saveAll().catch(() => undefined),
  };
}

export function useSettingsDraftsHost(onClose: () => void) {
  const [drafts, setDrafts] = useState<Record<string, Draft>>({});
  const [attention, setAttention] = useState(0);
  const dirty = Object.keys(drafts).length > 0;
  const current = useRef(drafts);
  current.current = drafts;

  const set = useCallback((id: string, draft: Draft | null) => {
    setDrafts((all) => {
      if (!draft) {
        if (!(id in all)) return all;
        const { [id]: _, ...rest } = all;
        return rest;
      }
      return { ...all, [id]: draft };
    });
  }, []);
  const saveAll = useCallback(
    () => Promise.all(Object.values(current.current).map((draft) => draft.save())),
    [],
  );
  const context = useMemo(() => ({ set, saveAll }), [set, saveAll]);

  return {
    dirty,
    close: () => {
      if (dirty) setAttention(Date.now());
      else onClose();
    },
    provide: (children: ReactNode) => (
      <DraftsContext.Provider value={context}>{children}</DraftsContext.Provider>
    ),
    bar: dirty ? (
      <SaveChangesBar
        attention={attention}
        onCancel={() => Object.values(current.current).forEach((draft) => draft.discard())}
        onSave={saveAll}
      />
    ) : null,
  };
}
