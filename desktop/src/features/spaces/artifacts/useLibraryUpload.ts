import { useState } from "react";
import { pickFiles } from "@/shared/lib/filePick";
import { notify } from "@misty-ui/desktop";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "./artifactEvents";
import type { Artifact } from "./artifactTypes";
import type { NewPlace } from "@/features/spaces/library/libraryNew";

const failureText = (cause: unknown, fallback: string) =>
  cause instanceof Error && cause.message
    ? cause.message
    : typeof cause === "string" && cause
      ? cause
      : fallback;

const extension = (name: string) => name.match(/\.[^.]+$/)?.[0].toLowerCase() ?? "";

export function useLibraryUpload(spaceId: string, onSaved: (saved: Artifact) => void) {
  const [busy, setBusy] = useState(false);
  const pick = async (artifact?: Artifact, place: NewPlace = {}) => {
    if (busy) return;
    setBusy(true);
    try {
      const files = await pickFiles({
        title: artifact ? "Upload new version" : "Upload files",
        accept: artifact ? extension(artifact.name) : undefined,
        multiple: !artifact,
      });
      for (const file of files) {
        if (artifact && extension(file.name) !== extension(artifact.name)) {
          notify({ message: "Choose a file of the same type for this version.", tone: "error" });
          return;
        }
        try {
          const saved = artifact
            ? await artifactsAPI.saveVersion(spaceId, artifact.id, file)
            : await artifactsAPI.create(spaceId, file.name, file, {
                place: place.notebookId
                  ? { notebook_id: place.notebookId }
                  : { shared: place.shared === true },
              });
          announceArtifact(saved);
          if (files.length === 1) onSaved(saved);
        } catch (cause) {
          notify({ message: failureText(cause, `${file.name} couldn’t upload.`), tone: "error" });
        }
      }
    } catch (cause) {
      notify({ message: failureText(cause, "Couldn’t open the selected files."), tone: "error" });
    } finally {
      setBusy(false);
    }
  };
  return { pick, busy };
}
