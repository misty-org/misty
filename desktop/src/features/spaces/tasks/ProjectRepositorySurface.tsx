import type { ComponentProps } from "react";
import { EmptyState, ToolSuspense, notify } from "@misty/ui";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { projectRepositoryPort } from "./project_ports";
import { repoWebUrl, shortRepoName } from "./project_repository_store";
import type { ProjectRepositoryViews, ProjectRepoSurface } from "./ProjectRepositoryViews";

export function forgeUrl(raw: string, surface: ProjectRepoSurface) {
  const root = repoWebUrl(raw);
  if (!root) return null;
  try {
    const url = new URL(root);
    if ((url.protocol !== "https:" && url.protocol !== "http:") || url.username || url.password)
      return null;
    const gitlab = url.hostname === "gitlab.com" || url.hostname.startsWith("gitlab.");
    if (gitlab || url.hostname === "github.com") {
      const tab =
        surface === "prs"
          ? gitlab
            ? "merge_requests"
            : "pulls"
          : surface === "diffs"
            ? "compare"
            : surface;
      url.pathname = url.pathname.replace(/\/+$/, "") + (gitlab ? "/-/" : "/") + tab;
    }
    return url.href;
  } catch {
    return null;
  }
}

export function ProjectRepositorySurface(props: ComponentProps<typeof ProjectRepositoryViews>) {
  const Views = projectRepositoryPort.maybe()?.Views;
  if (Views)
    return (
      <ToolSuspense label="Loading the repository" what="the repository">
        <Views {...props} />
      </ToolSuspense>
    );
  const url = forgeUrl(props.project.repository_url ?? "", props.surface);
  return (
    <EmptyState
      title={url ? shortRepoName(props.project.repository_url) : "Repository unavailable"}
      line={
        url
          ? "Open this view in your browser. Local checkout tools are on your computer."
          : "Open the project settings to check the repository link."
      }
      action={
        url
          ? {
              label: "Open in browser",
              onClick: () =>
                void openExternalLink(url).catch(() =>
                  notify({ message: "Couldn't open the repository.", tone: "error" }),
                ),
            }
          : { label: "Project settings", onClick: props.onOpenSettings }
      }
    />
  );
}
