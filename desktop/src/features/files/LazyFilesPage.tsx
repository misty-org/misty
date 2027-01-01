import { lazyTool, ToolSuspense } from "@misty-ui/desktop";

const FilesPage = lazyTool(async () => {
  const { FilesPage } = await import("./FilesPage");
  return { default: FilesPage };
});

export function LazyFilesPage() {
  return (
    <ToolSuspense label="Checking access to your files" what="Files">
      <FilesPage />
    </ToolSuspense>
  );
}
