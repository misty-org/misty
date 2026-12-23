import { useState } from "react";
import { pickFiles } from "@/shared/lib/file_pick";
import { notify } from "@misty/ui";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "./artifact_events";
import type { Artifact } from "./artifact_types";
import { failureText } from "./use_new_library_document";

const extension = (name: string) => name.match(/\.[^.]+$/)?.[0].toLowerCase() ?? "";

export function useLibraryUpload(spaceId: string, onSaved: (id: string) => void) {
  const [busy, setBusy] = useState(false);
  const pick = async (artifact?: Artifact) => {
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
            : await artifactsAPI.create(spaceId, file.name, file);
          announceArtifact(saved);
          onSaved(saved.id);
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
