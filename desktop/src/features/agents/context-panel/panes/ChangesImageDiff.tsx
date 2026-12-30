import { useEffect, useState } from "react";
import type { ChatFileChange } from "@/features/agents/context-panel/chat_activity_api";
import { filesAPI } from "@/features/agents/context-panel/files/files_api";
import { ImageDiffView } from "@/features/file-access";

/** An image the chat changed, before and after. */
export function ChangesImageDiff({ file }: { file: ChatFileChange }) {
  const [afterUrl, setAfterUrl] = useState<string | null>(null);
  const [beforeUrl, setBeforeUrl] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    const urls: string[] = [];
    const ext = file.relative.split(".").pop()?.toLowerCase() ?? "png";
    const mime =
      ext === "svg"
        ? "image/svg+xml"
        : ext === "jpg" || ext === "jpeg"
          ? "image/jpeg"
          : ext === "webp"
            ? "image/webp"
            : ext === "gif"
              ? "image/gif"
              : "image/png";
    if (file.before !== null) {
      const url = URL.createObjectURL(new Blob([file.before], { type: mime }));
      urls.push(url);
      setBeforeUrl(url);
    } else {
      setBeforeUrl(null);
    }
    if (file.after !== null) {
      const url = URL.createObjectURL(new Blob([file.after], { type: mime }));
      urls.push(url);
      setAfterUrl(url);
    } else if (!file.deleted) {
      void filesAPI
        .readBytes(file.path)
        .then((bytes) => {
          if (!active) return;
          const url = URL.createObjectURL(new Blob([bytes], { type: mime }));
          urls.push(url);
          setAfterUrl(url);
        })
        .catch(() => {
          if (active) setAfterUrl(null);
        });
    } else {
      setAfterUrl(null);
    }
    return () => {
      active = false;
      for (const u of urls) URL.revokeObjectURL(u);
    };
  }, [file.after, file.before, file.deleted, file.path, file.relative]);

  return <ImageDiffView beforeUrl={beforeUrl} afterUrl={afterUrl} name={file.relative} />;
}
