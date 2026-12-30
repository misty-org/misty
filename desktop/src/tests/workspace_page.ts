import type { WorkspaceView } from "@/features/app-windows";

interface PageOpener {
  addSurface(request: {
    surfaceId: "work";
    groupKey: "app:workbench";
    title: string;
    route: string;
    paneId?: string;
  }): WorkspaceView;
  focusView(id: string): boolean;
}

export function openPage(
  store: PageOpener,
  request: { url?: string; paneId?: string } = {},
): WorkspaceView {
  const name = request.url ? new URL(request.url).hostname : "new";
  const view = store.addSurface({
    surfaceId: "work",
    groupKey: "app:workbench",
    title: name,
    route: `/build?conversation=${name}`,
    paneId: request.paneId,
  });
  store.focusView(view.id);
  return view;
}
