import { lazy, Suspense, useState } from "react";
import { notify, type PictureEditorResult } from "@misty-ui/desktop";
import { pickFile } from "@shared/lib/filePick";
import { decodedPictureUrl, showPicturePreview } from "@shared/lib/picturePreviews";
import { MAX_PICTURE_BYTES, PICTURE_TYPES } from "@shared/lib/squarePng";

const PictureEditorDialog = lazy(() => import("./pictureEditorDialog"));

function nextFrame() {
  return new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
}

export function usePictureEditor({
  title,
  shape,
  previewKey,
  portraits,
  src,
  outline,
  uploadPicture,
  saveOutline,
  showOutline,
  removePicture,
}: {
  title?: string;
  shape?: "circle" | "tile";
  previewKey: string;
  portraits?: readonly { src: string; label: string }[];
  src: string | null;
  outline: string | null;
  uploadPicture: (png: Blob, url: string) => Promise<void>;
  saveOutline: (outline: string | null) => Promise<void>;
  showOutline: (outline: string | null) => void;
  removePicture?: () => Promise<void>;
}) {
  const [open, setOpen] = useState(false);
  const save = async ({ picture, outline: next }: PictureEditorResult) => {
    if (picture && picture.size > MAX_PICTURE_BYTES) throw new Error("That image is too large.");
    const url = picture ? await decodedPictureUrl(picture) : null;
    const before = outline;
    const outlineChanged = next !== before;
    if (url) showPicturePreview(previewKey, url);
    if (outlineChanged) showOutline(next);
    void (async () => {
      try {
        if (picture && url) await uploadPicture(picture, url);
        if (outlineChanged) await saveOutline(next);
        await nextFrame();
        if (url) showPicturePreview(previewKey, null);
      } catch (cause) {
        if (url) showPicturePreview(previewKey, null);
        if (outlineChanged) showOutline(before);
        notify({
          message: cause instanceof Error ? cause.message : "The picture wasn't saved. Try again.",
          tone: "error",
        });
      }
    })();
  };
  const dialog = open ? (
    <Suspense fallback={null}>
      <PictureEditorDialog
        key={previewKey}
        portraits={portraits}
        title={title}
        shape={shape}
        src={src}
        outline={outline}
        accept={PICTURE_TYPES}
        onChoose={() => pickFile({ title: "Choose a picture", accept: PICTURE_TYPES })}
        onSave={save}
        onRemove={removePicture}
        onClose={() => setOpen(false)}
      />
    </Suspense>
  ) : null;
  return { open: () => setOpen(true), dialog };
}
