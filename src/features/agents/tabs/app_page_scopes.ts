export interface AppPage {
  scopeId: string;
  appId: string;
  appName: string;
  beforeCall(runId: string): Promise<void>;
}

const pages = new Map<string, AppPage>();

export const appPageOfScope = (scopeId: string) => pages.get(scopeId);
