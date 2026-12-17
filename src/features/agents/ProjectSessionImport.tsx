// T3 3230a8a3 WelcomePage importGenerationRef. One explicit local scan or
// review can own the result at a time. Never turn a transcript into a thread.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ProjectSessionImportDialog } from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { onSpaceWindowSwitch } from "@/features/app-windows";
import {
  type BoundNativeSession,
  type SessionAccess,
  type SessionCandidate,
  type SessionResumeReview,
  type ImportedNativeSession,
  scanProjectSessions,
  readProjectSession,
  changeSavedSession,
  verifySessionAccess,
  prepareSessionResume,
  resolveBoundAgentName,
  bindProjectSession,
  openBoundSessionThread,
  UnsupportedSessionImport,
} from "./session_import";

const boundRef = (value: BoundNativeSession): BoundNativeSession => ({
  threadId: value.threadId,
  channelId: value.channelId,
  agentId: value.agentId,
});

type Action = "scan" | "read" | "save" | "check" | "targets" | "import" | "open";
export function ProjectSessionImport({
  access,
  close,
  onOpenRoute,
}: {
  access: SessionAccess & { name: string };
  close(): void;
  onOpenRoute?(route: string): void;
}) {
  const [rows, list] = useState<SessionCandidate[]>();
  const [transcript, review] = useState<ImportedNativeSession>();
  const [resume, setResume] = useState<SessionResumeReview>();
  const [pending, setPending] = useState<Action>();
  const [problem, error] = useState<string>();
  const epoch = useRef<symbol | null>(null);
  const live = useRef(false);
  const action = useRef<Action | undefined>(undefined);
  function dismiss() {
    live.current = false;
    epoch.current = null;
    action.current = undefined;
    review(undefined);
    setResume(undefined);
    list(undefined);
    close();
  }
  async function run(kind: Action, item?: SessionCandidate, extra?: boolean | string) {
    if (action.current || !live.current) return;
    if (!access.current() || document.hidden) return dismiss();
    const generation = Symbol();
    epoch.current = generation;
    const current = () =>
      live.current && epoch.current === generation && !document.hidden && access.current();
    const guarded = { ...access, current };
    action.current = kind;
    setPending(kind);
    error(undefined);
    try {
      if (kind === "scan") {
        list(undefined);
        review(undefined);
        setResume(undefined);
        const candidates = await scanProjectSessions(guarded);
        if (current()) list(candidates);
      } else if (kind === "check") {
        await verifySessionAccess(guarded);
      } else if (item && kind === "read") {
        setResume(undefined);
        const text = await readProjectSession(guarded, item);
        if (current()) review(text);
      } else if (item && kind === "save" && typeof extra === "boolean") {
        const saved = await changeSavedSession(guarded, item.id, extra);
        if (current()) {
          list((before) =>
            before
              ?.filter((entry) => !entry.missing || saved.has(entry.id))
              .map((entry) => ({ ...entry, saved: saved.has(entry.id) })),
          );
        }
      } else if (item && kind === "targets") {
        const reviewState = await prepareSessionResume(guarded, item);
        if (current()) setResume(reviewState);
      } else if (item && kind === "import" && typeof extra === "string") {
        const target = resume?.targets.find((candidate) => candidate.id === extra);
        if (!target) throw Error("Choose a private agent.");
        const bound = await bindProjectSession(guarded, item, target);
        if (!current()) return;
        const ref = boundRef(bound);
        if (!bound.created) {
          const name = await resolveBoundAgentName(guarded, ref);
          if (!current()) return;
          setResume({
            targets: [],
            imported: {
              ...ref,
              name,
            },
          });
          return;
        }
        list((before) =>
          before?.map((entry) => (entry.id === item.id ? { ...entry, bound: ref } : entry)),
        );
        await openBoundSessionThread(guarded, ref, onOpenRoute);
        if (current()) dismiss();
      } else if (item && kind === "open") {
        const source = item.bound ?? (transcript?.id === item.id ? resume?.imported : undefined);
        if (!source) throw Error("This session is not linked to a private thread.");
        await openBoundSessionThread(guarded, boundRef(source), onOpenRoute);
        if (current()) dismiss();
      }
    } catch (cause) {
      if (current()) {
        list(undefined);
        review(undefined);
        setResume(undefined);
        error(
          cause instanceof UnsupportedSessionImport
            ? "Update Misty to scan sessions in one checkout."
            : "Couldn’t verify these local sessions. Check the folder link and scan again.",
        );
      }
    } finally {
      if (epoch.current === generation && live.current) {
        if (!current()) dismiss();
        else {
          action.current = undefined;
          setPending(undefined);
        }
      }
    }
  }
  useLayoutEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
      epoch.current = null;
    };
  }, []);
  useEffect(() => {
    if (!access.current() || document.hidden) {
      dismiss();
      return;
    }
    function check() {
      if (!access.current() || document.hidden) dismiss();
      else if (rows) void run("check");
    }
    const off = onSpaceWindowSwitch(dismiss);
    document.addEventListener("visibilitychange", check);
    window.addEventListener("focus", check);
    window.addEventListener(apiSessionInvalidEvent, dismiss);
    return () => {
      off();
      document.removeEventListener("visibilitychange", check);
      window.removeEventListener("focus", check);
      window.removeEventListener(apiSessionInvalidEvent, dismiss);
    };
  });
  return (
    <ProjectSessionImportDialog
      project={access.name}
      folder={access.checkout.folder}
      rows={rows}
      transcript={transcript}
      resume={resume}
      pending={pending}
      error={problem}
      onScan={() => void run("scan")}
      onRead={(id) => {
        const row = rows?.find((item) => item.id === id && !item.missing);
        if (row) void run("read", row);
      }}
      onChange={(id, add) => {
        const row = rows?.find((item) => item.id === id);
        if (
          row &&
          row.saved !== add &&
          ((transcript?.id === id && !row.missing) || (!add && row.missing))
        )
          void run("save", row, add);
      }}
      onPrepare={(id) => {
        const row = rows?.find((item) => item.id === id && !item.missing && !item.bound);
        if (row && transcript?.id === id && transcript.canResume) void run("targets", row);
      }}
      onImport={(id, targetId) => {
        const row = rows?.find((item) => item.id === id && !item.missing && !item.bound);
        if (row && transcript?.id === id && transcript.canResume) void run("import", row, targetId);
      }}
      onOpenThread={(id) => {
        const row = rows?.find((item) => item.id === id && !item.missing);
        if (row) void run("open", row);
      }}
      onClose={dismiss}
      onBack={() => {
        if (resume) setResume(undefined);
        else review(undefined);
      }}
    />
  );
}
