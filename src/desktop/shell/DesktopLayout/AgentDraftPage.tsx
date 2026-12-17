// Adapted from T3 Code's _chat.draft.$draftId and ThreadRouteView
// (3230a8a3, MIT © 2026 T3 Tools Inc.). A local draft is an independent
// record before and after handoff. Opening it never contacts an agent.
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  EmptyState,
  ErrorState,
  LocalDraftHandoff,
  LocalDraftList,
  LocalPromptDraft,
  PaneLoading,
  notify,
  useConfirmDelete,
  type DraftDestination,
} from "@misty/ui";
import { apiSessionInvalidEvent, readAPISessionGeneration } from "@/api/client/session";
import {
  assertDraftOwner,
  createLinkedPromptDraft,
  draftRequestForLocalAgent,
  listLocalAgentDraftTargets,
  listPrivateDraftChannels,
  listPrivateDraftComputers,
  localDrafts,
  useAgentAccountId,
  type DraftOwner,
  type LocalAgentDraftTarget,
  type LocalDraft,
  type LocalDraftPreview,
  type PrivateDraftChannel,
} from "@/features/agents";
import { OFFERED_ENGINES, ENGINE_NAMES } from "@/features/engine-config/channels";
import { useProfileWindowStore, useWorkspaceViewShown } from "@/features/app-windows";
import { useWindowSpace } from "@/features/spaces";
import { agentDraftLink, agentDraftPath, agentDraftsPath } from "@/shared/lib/agent_draft_route";
import { requestOpenRoute } from "@/shared/lib/open_route";

export default function AgentDraftPage({ id }: { id?: string }) {
  const account = useAgentAccountId();
  const profile = useProfileWindowStore((state) => state.profile.id);
  const space = useWindowSpace();
  const generation = readAPISessionGeneration();
  const [expired, setExpired] = useState<number>();
  useEffect(() => {
    const dismiss = () => setExpired(generation);
    window.addEventListener(apiSessionInvalidEvent, dismiss);
    return () => window.removeEventListener(apiSessionInvalidEvent, dismiss);
  }, [generation]);
  if (
    !account ||
    !profile ||
    !space?.id ||
    (space.is_personal && space.owner_user_id !== account) ||
    expired === generation
  )
    return <EmptyState title="Open the original Space to use local drafts" />;
  const owner = { account, profile, spaceId: space.id, generation };
  return (
    <DraftEditor
      key={JSON.stringify([account, profile, space.id, generation, id])}
      owner={owner}
      spaceName={space.name}
      id={id}
    />
  );
}

type Destination =
  | { kind: "new"; rows: PrivateDraftChannel[] }
  | { kind: "existing"; rows: LocalAgentDraftTarget[] };
type Work = "reading" | "saving" | "choosing" | "computers" | "opening" | "discarding" | "copying";
function DraftEditor({
  owner,
  id,
  spaceName,
}: {
  owner: DraftOwner;
  id?: string;
  spaceName: string;
}) {
  const navigate = useNavigate();
  const shown = useWorkspaceViewShown();
  const [rows, setRows] = useState<LocalDraftPreview[]>();
  const [saved, setSaved] = useState<LocalDraft>();
  const [text, setText] = useState("");
  const [busy, setBusy] = useState<Work>();
  const [error, setError] = useState("");
  const [target, setTarget] = useState<Destination>();
  const [choice, setChoice] = useState("");
  const [engine, setEngine] = useState("");
  const [computers, setComputers] = useState<{ value: string; label: string }[]>();
  const [computer, setComputer] = useState("");
  const resetChoice = useCallback((next = "") => {
    setChoice(next);
    setComputers(undefined);
    setComputer("");
  }, []);
  const resetTarget = useCallback(
    (next?: Destination) => {
      setTarget(next);
      setEngine("");
      resetChoice();
    },
    [resetChoice],
  );
  const [refresh, setRefresh] = useState(0);
  const mounted = useRef(false);
  const active = useRef(false);
  const working = useRef(false);
  const { confirm, dialog } = useConfirmDelete();
  const dirty = text !== (saved?.text ?? "");
  const changed = useRef(dirty);
  useLayoutEffect(() => {
    changed.current = dirty;
  }, [dirty]);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  useLayoutEffect(() => {
    active.current = shown;
    return () => {
      active.current = false;
    };
  }, [shown]);
  const checkOwner = () => {
    if (!mounted.current || !active.current) throw Error("Reopen this draft before continuing.");
    assertDraftOwner(owner);
  };
  const { account, profile, spaceId, generation } = owner;
  useEffect(() => {
    if (!shown) return;
    let live = true;
    const scope = { account, profile, spaceId, generation };
    const read = async () => {
      try {
        if (id) {
          const item = await localDrafts.read(scope, id);
          if (!live) return;
          setSaved(item);
          setText(item.text);
        } else {
          const list = await localDrafts.list(scope);
          if (!live) return;
          setRows(list);
        }
        setError("");
      } catch (cause) {
        if (live) {
          if (id) {
            setSaved(undefined);
            setText("");
          }
          setError(cause instanceof Error ? cause.message : "Couldn’t read local drafts.");
        }
      } finally {
        if (live) setBusy(undefined);
      }
    };
    if (!working.current && (!id || !changed.current)) {
      setBusy("reading");
      resetTarget();
      void read();
    }
    return () => {
      live = false;
    };
  }, [account, profile, spaceId, generation, id, shown, refresh, resetTarget]);

  const perform = async (kind: Work, work: () => Promise<void>) => {
    if (busy || working.current) return;
    working.current = true;
    setBusy(kind);
    setError("");
    try {
      checkOwner();
      await work();
    } catch (cause) {
      if (mounted.current)
        setError(
          cause instanceof Error
            ? cause.message
            : "Couldn’t complete this action. Your draft was not sent.",
        );
    } finally {
      working.current = false;
      if (mounted.current) setBusy(undefined);
    }
  };

  const save = (copy = false) =>
    perform("saving", async () => {
      if (!dirty || !text.trim()) return;
      const next = await localDrafts.save(owner, text, copy ? undefined : saved);
      checkOwner();
      if (id !== next.id) navigate(agentDraftPath(next.id), { replace: true });
      else setSaved(next);
    });
  const discard = () =>
    perform("discarding", async () => {
      if (
        !saved ||
        !(await confirm({
          title: "Discard this local draft?",
          what: "The saved prompt and any unsaved edits will be removed from this device. Existing threads stay unchanged.",
          confirmLabel: "Discard",
        }))
      )
        return;
      checkOwner();
      await localDrafts.discard(owner, saved);
      checkOwner();
      navigate(agentDraftsPath, { replace: true });
    });
  const copy = () =>
    perform("copying", async () => {
      if (!saved || dirty) return;
      await navigator.clipboard.writeText(agentDraftLink(saved.id));
      checkOwner();
      notify({ message: "Copied a link for this profile, Space and device." });
    });
  const choose = (kind: DraftDestination) =>
    perform("choosing", async () => {
      const next: Destination =
        kind === "new"
          ? {
              kind,
              rows: (await listPrivateDraftChannels(spaceId)).filter(
                (row) => row.spaceId === spaceId,
              ),
            }
          : {
              kind,
              rows: (await listLocalAgentDraftTargets(spaceId)).filter(
                (row) => row.spaceId === spaceId,
              ),
            };
      checkOwner();
      resetTarget(next);
    });
  const channel = target?.kind === "new" && choice ? target.rows[Number(choice)] : undefined;
  const engines = OFFERED_ENGINES.filter(
    (id) => target?.kind === "new" && target.rows.some((row) => row.engine === id),
  ).map((id) => ({ value: id, label: ENGINE_NAMES[id] }));
  const loadComputers = () =>
    perform("computers", async () => {
      if (!channel?.engine || spaceId !== channel.spaceId) return;
      const rows = await listPrivateDraftComputers(channel, checkOwner);
      checkOwner();
      setComputers(rows);
      setComputer("");
    });
  const open = () =>
    perform("opening", async () => {
      if (!target || !choice || !text.trim() || (saved && dirty)) return;
      // Another window may have discarded or changed this copy while the
      // picker was open. Never hand off a superseded prompt.
      if (saved) {
        const current = await localDrafts.read(owner, saved.id);
        checkOwner();
        if (current.revision !== saved.revision || current.text !== text)
          throw Error("The saved draft changed in another window. Reopen it to continue.");
      }
      const index = Number(choice);
      if (target.kind === "new") {
        if (!channel || channel.spaceId !== spaceId || (engine && channel.engine !== engine))
          return;
        try {
          if (computer) {
            if (!computers?.some((item) => item.value === computer)) return;
            await createLinkedPromptDraft(channel, text, checkOwner, undefined, computer);
          } else await createLinkedPromptDraft(channel, text, checkOwner);
        } catch {
          if (computer) {
            setComputers(undefined);
            setComputer("");
            throw Error(
              "Check the agent and computer again. An empty thread may have been created. Nothing was sent.",
            );
          }
          throw Error(
            "Couldn’t open the draft. Check for an empty thread before retrying. Nothing was sent.",
          );
        }
      } else {
        const thread = target.rows[index];
        if (!thread || thread.spaceId !== spaceId) return;
        await draftRequestForLocalAgent(thread, text, checkOwner);
      }
      if (mounted.current) resetTarget();
    });
  const visit = (path: string) => (dirty ? requestOpenRoute(path, true) : navigate(path));
  if (id ? !saved : !rows) {
    if (error)
      return (
        <ErrorState
          title="Local drafts unavailable"
          line={error}
          action={{ label: "Try again", onClick: () => setRefresh((n) => n + 1) }}
        />
      );
    return <PaneLoading label="Opening local drafts" />;
  }
  return (
    <>
      <LocalPromptDraft
        spaceName={spaceName}
        prompt={text}
        savedAt={saved?.savedAt}
        busy={!!busy}
        dirty={dirty}
        error={error}
        onChange={(next) => {
          setText(next);
          if (saved) resetTarget();
          setError("");
        }}
        onSave={() => void save()}
        onSaveCopy={() => void save(true)}
        onCopy={() => void copy()}
        onDiscard={() => void discard()}
        onOpenList={() => visit(agentDraftsPath)}
      >
        {busy && busy !== "discarding" && (
          <PaneLoading
            inline
            label={
              busy === "choosing"
                ? "Finding private agents"
                : busy === "computers"
                  ? "Checking approved computers"
                  : busy === "opening"
                    ? "Opening private composer"
                    : busy === "saving"
                      ? "Saving draft"
                      : "Checking draft"
            }
          />
        )}
        {(!saved || !dirty) && (
          <LocalDraftHandoff
            kind={target?.kind}
            choice={choice}
            busy={!!busy}
            options={
              target?.rows.flatMap((row, index) => {
                if ("label" in row && engine && row.engine !== engine) return [];
                const provider =
                  "label" in row && !engine && engines.find((entry) => entry.value === row.engine);
                return [
                  {
                    value: String(index),
                    label:
                      "label" in row
                        ? row.label + (provider ? " / " + provider.label : "")
                        : row.agentName + " / " + row.threadName,
                  },
                ];
              }) ?? []
            }
            canContinue={!!text.trim()}
            engines={{
              options: engines,
              value: engine,
              onChange: (value) => {
                setEngine(value);
                resetChoice();
                setError("");
              },
            }}
            computers={
              channel?.engine
                ? {
                    checked: !!computers,
                    value: computer,
                    options: computers ?? [],
                    onChange: setComputer,
                    onCheck: () => void loadComputers(),
                  }
                : undefined
            }
            onChoice={(value) => {
              resetChoice(value);
              setError("");
            }}
            onLoad={(kind) => void choose(kind)}
            onConfirm={() => void open()}
            onCancel={() => {
              resetTarget();
              setError("");
            }}
          />
        )}
        {!saved && rows && (
          <LocalDraftList
            rows={rows}
            busy={!!busy}
            onOpen={(key) => visit(agentDraftPath(key))}
            onReload={() => setRefresh((n) => n + 1)}
          />
        )}
      </LocalPromptDraft>
      {dialog}
    </>
  );
}
