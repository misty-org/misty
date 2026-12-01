export interface AppPage {
  scopeId: string;
  appId: string;
  appName: string;
  beforeCall(runId: string): Promise<void>;
}

const pages = new Map<string, AppPage>();

export const appPageScope = (mount: string) => `app-scope-${mount}`;

export function registerAppPage(page: AppPage) {
  pages.set(page.scopeId, page);
  return () => {
    if (pages.get(page.scopeId) === page) pages.delete(page.scopeId);
  };
}

export const appPageOfScope = (scopeId: string) => pages.get(scopeId);

export const appPageOfApp = (appId: string) =>
  [...pages.values()].find((page) => page.appId === appId);
