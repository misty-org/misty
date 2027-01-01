import { EmbeddedUniversalPreview, fileUrl } from "@features/files/access";

export function FilePreviewPane({
  path,
  name,
  modifiedMs,
}: {
  path: string;
  name: string;
  modifiedMs: number;
}) {
  return (
    <div className="relative flex min-h-0 min-w-0 flex-1 items-center justify-center overflow-hidden">
      <EmbeddedUniversalPreview
        key={`${path}:${modifiedMs}`}
        name={name}
        mimeType=""
        url={fileUrl(path, modifiedMs)}
      />
    </div>
  );
}
