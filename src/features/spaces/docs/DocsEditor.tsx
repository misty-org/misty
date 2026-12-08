import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { notify, PaneLoading } from "@misty/ui";
import { useAuth } from "@/features/account";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact, onArtifactChange } from "@/features/spaces/artifacts/artifact_events";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { TaskTextEditor, type TaskEditorHandle, type TaskEditorRoom } from "@/features/spaces/tasks/TaskTextEditor";
import { personColor } from "@/shared/lib/person_tone";
import { DOCS_FIELD, openDocsRoom, type DocsRoom, type DocsRoomState } from "./docs_room";

const SAVE_AFTER_MS = 1_500;

export interface DocsNames {
  agent(id: string): string;
  member(id: string): string;
}

type Loaded = { state: "loading" } | { state: "failed"; error: string } | { state: "ready"; markdown: string };

const failure = (cause: unknown, fallback: string) =>
  cause instanceof Error && cause.message ? cause.message : fallback;

/**
 * A Markdown artifact as a document, filling the page it is placed in: the task editor's rich text
 * over the artifact's own file.
 *
 * In a Project (live): everyone with the document open shares one room, so typing and cursors
 * appear as they happen, and the room writes the file back as new versions by itself. Without a
 * Project, or if the room can't be reached, it is one person's copy that saves itself as versions.
 * Either way a version an agent saved arrives in the open document with a notice naming who wrote it.
 */
export function DocsEditor(props: { artifact: Artifact; names: DocsNames }) {
  const { artifact, names } = props;
  const spaceId = artifact.space_id;
  const { user } = useAuth();
  const wantsLive = Boolean(artifact.project_id);
  const [roomFailed, setRoomFailed] = useState(false);
  const [room, setRoom] = useState<DocsRoom | null>(null);
  const [roomState, setRoomState] = useState<DocsRoomState | null>(null);
  const live = wantsLive && !roomFailed;

  const namesRef = useRef(names);
  useEffect(() => {
    namesRef.current = names;
  });
  const editor = useRef<TaskEditorHandle>(null);
  const version = useRef(artifact.current_version);

  useEffect(() => {
    if (!live) return;
    const controller = new AbortController();
    let opened: DocsRoom | null = null;
    let off: (() => void) | undefined;
    void openDocsRoom(spaceId, artifact.id, {
      signal: controller.signal,
      notice: (message) => notify({ message, tone: "error" }),
    }).then(
      (made) => {
        if (controller.signal.aborted) {
          made.close();
          return;
        }
        opened = made;
        off = made.onState(setRoomState);
        setRoomState(made.state());
        setRoom(made);
      },
      (cause: unknown) => {
        if (controller.signal.aborted) return;
        notify({
          message: `${failure(cause, "The live room couldn't be reached.")} Opened as your own copy.`,
          tone: "error",
        });
        setRoomFailed(true);
      },
    );
    return () => {
      controller.abort();
      off?.();
      opened?.close();
      setRoom(null);
      setRoomState(null);
    };
  }, [live, spaceId, artifact.id]);

  const editorRoom = useMemo<TaskEditorRoom | undefined>(
    () =>
      room && user
        ? {
            doc: room.room.doc,
            awareness: room.room.awareness,
            field: DOCS_FIELD,
            user: { name: user.username, color: personColor(user.id) },
          }
        : undefined,
    [room, user],
  );

  /* The versioned copy: used without a live room. */
  const [loaded, setLoaded] = useState<Loaded>({ state: "loading" });
  const [round, setRound] = useState(0);
  const latest = useRef("");
  const dirty = useRef(false);
  const timer = useRef<number | undefined>(undefined);
  const saving = useRef<Promise<void>>(Promise.resolve());

  useEffect(() => {
    if (live) return;
    let current = true;
    setLoaded({ state: "loading" });
    void (async () => {
      try {
        const latestArtifact = await artifactsAPI.get(spaceId, artifact.id);
        const text = await (
          await artifactsAPI.content(spaceId, artifact.id, latestArtifact.current_version)
        ).text();
        if (!current) return;
        version.current = latestArtifact.current_version;
        latest.current = text;
        dirty.current = false;
        setLoaded({ state: "ready", markdown: text });
      } catch (cause) {
        if (current) setLoaded({ state: "failed", error: failure(cause, "The document couldn't load.") });
      }
    })();
    return () => {
      current = false;
    };
  }, [live, spaceId, artifact.id, round]);

  const save = useCallback(() => {
    window.clearTimeout(timer.current);
    saving.current = saving.current.then(async () => {
      if (!dirty.current) return;
      const markdown = latest.current;
      try {
        const saved = await artifactsAPI.saveVersion(
          spaceId,
          artifact.id,
          new Blob([markdown], { type: "text/markdown" }),
        );
        version.current = saved.current_version;
        if (latest.current === markdown) dirty.current = false;
        announceArtifact(saved);
      } catch {
        notify({ message: "The document couldn't be saved.", tone: "error" });
      }
    });
    return saving.current;
  }, [spaceId, artifact.id]);

  useEffect(
    () => () => {
      if (dirty.current) void save();
    },
    [save],
  );

  /* A version someone else saved, most often an agent writing the file. */
  useEffect(
    () =>
      onArtifactChange((change) => {
        if (change.kind !== "changed" || change.artifact.id !== artifact.id) return;
        const arrived = change.artifact.current_version;
        if (arrived <= version.current) return;
        version.current = arrived;
        const fetchIt = async () => {
          const [text, versions] = await Promise.all([
            artifactsAPI.content(spaceId, artifact.id, arrived).then((blob) => blob.text()),
            artifactsAPI.versions(spaceId, artifact.id),
          ]);
          const saved = versions.find((item) => item.version === arrived);
          const who = saved?.saved_by_agent_id
            ? namesRef.current.agent(saved.saved_by_agent_id)
            : saved
              ? namesRef.current.member(saved.saved_by_user_id)
              : "";
          return { text, who: who || "Someone", byAgent: Boolean(saved?.saved_by_agent_id) };
        };
        const failed = () => notify({ message: "The new version of this document couldn't be loaded.", tone: "error" });
        if (room) {
          /* Live: people's typing is already in the room, and the room saved this version itself.
             An agent's file write is the only one the room doesn't have. */
          void fetchIt().then(({ text, who, byAgent }) => {
            if (!byAgent) return;
            notify({
              message: `${who} updated this document`,
              action: { label: "Show their version", onSelect: () => room.replace(text) },
            });
          }, failed);
          return;
        }
        const apply = () =>
          void fetchIt().then(({ text, who }) => {
            latest.current = text;
            dirty.current = false;
            editor.current?.setMarkdown(text);
            notify({ message: `${who} updated this document` });
          }, failed);
        if (dirty.current)
          notify({
            message: "This document was changed while you were editing",
            action: { label: "Load their version", onSelect: apply },
          });
        else apply();
      }),
    [spaceId, artifact.id, room],
  );

  if (live) {
    if (!room || !roomState?.loaded || !editorRoom)
      return (
        <div className="grid h-full min-h-0 place-items-center">
          <PaneLoading label="Opening the document" what="the document" />
        </div>
      );
    return (
      <Page>
        <TaskTextEditor
          ref={editor}
          spaceId={spaceId}
          markdown=""
          room={editorRoom}
          editable={roomState.editable}
          size="task"
          label={artifact.name}
          placeholder="Start writing"
          autoFocus
        />
      </Page>
    );
  }

  return loaded.state === "ready" ? (
    <Page>
      <TaskTextEditor
        ref={editor}
        spaceId={spaceId}
        markdown={loaded.markdown}
        editable
        size="task"
        label={artifact.name}
        placeholder="Start writing"
        autoFocus
        onChange={(markdown) => {
          latest.current = markdown;
          dirty.current = true;
          window.clearTimeout(timer.current);
          timer.current = window.setTimeout(() => void save(), SAVE_AFTER_MS);
        }}
      />
    </Page>
  ) : (
    <div className="grid h-full min-h-0 place-items-center">
      <PaneLoading
        label="Loading the document"
        what="the document"
        error={loaded.state === "failed" ? loaded.error : null}
        onRetry={() => setRound((value) => value + 1)}
      />
    </div>
  );
}

function Page({ children }: { children: React.ReactNode }) {
  return (
    <div className="h-full min-h-0 overflow-y-auto">
      <div className="mx-auto w-full max-w-3xl px-8 py-8">{children}</div>
    </div>
  );
}
