import { useCallback, useEffect, useRef, useState } from "react";
import { notify } from "@misty-ui/desktop";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "./artifactEvents";
import { rememberOwnArtifactText, type ArtifactTextSession } from "./artifactTextFindStore";
import type { Artifact } from "./artifactTypes";

const MAX_UNDO = 50;

function failureText(cause: unknown, fallback: string) {
  if (typeof cause === "string" && cause.trim()) return cause;
  return cause instanceof Error && cause.message ? cause.message : fallback;
}

/** The artifact's text as it is edited here, saved as a new version on every change, with undo and redo. */
export function useArtifactTextHistory({
  artifact,
  version,
  session,
  editable,
  initialText,
  onTextReady,
}: {
  artifact: Artifact;
  version: number;
  session: ArtifactTextSession;
  editable: boolean;
  initialText: string;
  onTextReady?(text: string): void;
}) {
  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const [text, setText] = useState(() =>
    session.ownVersions.has(version) && session.latestText !== undefined
      ? session.latestText
      : initialText,
  );
  const textRef = useRef(text);
  textRef.current = text;
  useEffect(() => {
    onTextReady?.(text);
  }, [onTextReady, text]);

  useEffect(() => {
    if (session.ownVersions.has(version)) {
      session.ownVersions.delete(version);
      if (session.latestText !== undefined && session.latestText !== textRef.current) {
        setText(session.latestText);
      }
      return;
    }
    if (initialText === textRef.current) return;
    session.latestText = initialText;
    session.undoStack = [];
    session.redoStack = [];
    setText(initialText);
  }, [initialText, session, version]);

  const persistText = useCallback(
    (nextText: string, previousText: string) => {
      const spaceId = artifact.space_id;
      const artifactId = artifact.id;
      session.latestText = nextText;
      session.saveChain = session.saveChain.then(async () => {
        try {
          const bytes = new TextEncoder().encode(nextText);
          const saved = await artifactsAPI.saveVersion(spaceId, artifactId, bytes);
          session.ownVersions.add(saved.current_version);
          rememberOwnArtifactText(spaceId, artifactId, saved.current_version, nextText);
          announceArtifact(saved);
        } catch (cause) {
          if (session.latestText === nextText) {
            session.latestText = previousText;
            if (session.undoStack.at(-1) === previousText) session.undoStack.pop();
            if (mountedRef.current) setText(previousText);
          }
          notify({
            tone: "error",
            message: failureText(cause, "Changes couldn't be saved."),
          });
        }
      });
    },
    [artifact.id, artifact.space_id, session],
  );

  const commitChange = useCallback(
    (nextText: string) => {
      const before = textRef.current;
      if (nextText === before) return;
      session.undoStack = [...session.undoStack.slice(-(MAX_UNDO - 1)), before];
      session.redoStack = [];
      setText(nextText);
      persistText(nextText, before);
    },
    [persistText, session],
  );

  const undo = useCallback(() => {
    if (!editable) return false;
    const previous = session.undoStack.pop();
    if (previous === undefined) return false;
    const before = session.latestText ?? textRef.current;
    session.redoStack.push(before);
    if (mountedRef.current) setText(previous);
    persistText(previous, before);
    return true;
  }, [editable, persistText, session]);

  const redo = useCallback(() => {
    if (!editable) return false;
    const next = session.redoStack.pop();
    if (next === undefined) return false;
    const before = session.latestText ?? textRef.current;
    session.undoStack.push(before);
    if (mountedRef.current) setText(next);
    persistText(next, before);
    return true;
  }, [editable, persistText, session]);

  return { text, textRef, commitChange, undo, redo };
}
