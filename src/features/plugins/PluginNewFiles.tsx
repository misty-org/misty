// Adapted from Orca's plugin-new-files.ts and tab-create-menu-options.ts.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { useLayoutEffect, useState, useSyncExternalStore } from "react";
import { NewFileDraft } from "@misty/ui";
import { commandRegistry } from "@/features/commands";
import { invoke } from "@/shared/platform/native_invoke";
import type { Installation } from "./library";

const prefix = "new-plugin-file:";
interface FileDraft {
  id: string;
  source: string;
  title: string;
  extension: string;
  initialText: string;
}
export function collectActivePluginNewFiles(installed: Installation[]): FileDraft[] {
  return installed
    .filter(({ enabled, release }) => enabled && !release.unsupported.length)
    .flatMap(({ release }) =>
      release.manifest.contributes.newFiles.map(({ id, title, extension, template }) => ({
        id: prefix + release.key + "/" + id,
        source: release.manifest.name,
        title,
        extension,
        initialText: template ? release.assets[template] : "",
      })),
    );
}
export function usePluginNewFiles() {
  const commands = useSyncExternalStore(commandRegistry.subscribe, commandRegistry.getSnapshot);
  return commands.filter((c) => c.id.startsWith(prefix));
}

export function PluginNewFiles({ installed }: { installed: Installation[] }) {
  const [draft, setDraft] = useState<FileDraft>();
  useLayoutEffect(() => {
    let live = true;
    const dispose = collectActivePluginNewFiles(installed).map((type) =>
      commandRegistry.register({
        id: type.id,
        title: () => type.title + " (" + type.source + ")",
        keywords: () => [type.extension, type.source, "new file"],
        run: () => {
          if (live) setDraft((current) => current ?? type);
        },
      }),
    );
    return () => {
      live = false;
      dispose.forEach((release) => release());
    };
  }, [installed]);
  if (!draft) return null;
  return (
    <NewFileDraft
      source={draft.source}
      extension={draft.extension}
      initialText={draft.initialText}
      onClose={() => setDraft(undefined)}
      onSave={(content) =>
        invoke<boolean>("files_save_new_text", { extension: draft.extension, content })
      }
    />
  );
}
