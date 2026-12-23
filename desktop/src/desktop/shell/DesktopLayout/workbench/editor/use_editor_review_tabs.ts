import { useCallback, useState } from "react";
import type { CommitGraphEntry } from "@misty/ui";
import type { EditorReviewTab, GitManagerTab } from "@/features/editor";

export function useEditorReviewTabs() {
  const [tabs, setTabs] = useState<EditorReviewTab[]>([]);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [gitManager, setGitManager] = useState<{
    open: boolean;
    tab: GitManagerTab;
    initialRef?: string;
  }>({ open: false, tab: "branches" });
  const [forcePushOpen, setForcePushOpen] = useState(false);

  const openCommitDiff = useCallback((commit: CommitGraphEntry) => {
    const id = `commit:${commit.sha}`;
    setTabs((prev) =>
      prev.some((t) => t.id === id)
        ? prev
        : [
            ...prev,
            { id, kind: "commit", sha: commit.sha, label: commit.subject || commit.shortSha },
          ],
    );
    setActiveId(id);
  }, []);

  const openCommitBySha = useCallback((sha: string) => {
    const id = `commit:${sha}`;
    setTabs((prev) =>
      prev.some((t) => t.id === id)
        ? prev
        : [...prev, { id, kind: "commit", sha, label: sha.slice(0, 7) }],
    );
    setActiveId(id);
  }, []);

  const openFileDiff = useCallback((path: string, staged: boolean) => {
    const id = `file:${staged ? "staged" : "working"}:${path}`;
    const name = path.split("/").pop() ?? path;
    setTabs((prev) =>
      prev.some((t) => t.id === id)
        ? prev
        : [
            ...prev,
            {
              id,
              kind: "file",
              path,
              staged,
              label: staged ? `${name} (staged)` : name,
            },
          ],
    );
    setActiveId(id);
  }, []);

  const closeReviewTab = useCallback((id: string) => {
    setTabs((prev) => {
      const next = prev.filter((t) => t.id !== id);
      setActiveId((current) => (current === id ? (next[next.length - 1]?.id ?? null) : current));
      return next;
    });
  }, []);

  const openGitManager = useCallback((tab: GitManagerTab = "branches", initialRef?: string) => {
    setGitManager({ open: true, tab, initialRef });
  }, []);

  const closeGitManager = useCallback(() => {
    setGitManager((prev) => ({ ...prev, open: false }));
  }, []);

  return {
    tabs,
    activeId,
    setActiveId,
    openCommitDiff,
    openCommitBySha,
    openFileDiff,
    closeReviewTab,
    gitManager,
    openGitManager,
    closeGitManager,
    forcePushOpen,
    setForcePushOpen,
  };
}
