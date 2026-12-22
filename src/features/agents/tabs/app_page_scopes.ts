export interface AppPage {
  scopeId: string;
  appId: string;
  appName: string;
  beforeCall(runId: string): Promise<void>;
}

const pages = new Map<string, AppPage>();

export function registerAppPage(page: AppPage) {
  pages.set(page.scopeId, page);
  return () => {
    if (pages.get(page.scopeId) === page) pages.delete(page.scopeId);
  };
}

export const appPageOfScope = (scopeId: string) => pages.get(scopeId);
