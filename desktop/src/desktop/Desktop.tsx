import "@/setup/featureSeamsDesktop";
import "@/setup/settingsEffects";
import "@/setup/settingsSections";
import { initializeHostAgentsRuntime } from "@/features/agents/hostAgentsRuntime";
import { installExternalLinkRouting } from "@/shared/platform/openExternalLink";
import ReactDOM from "react-dom/client";
import { AppErrorBoundary } from "@/setup/AppErrorBoundary";
import { applyCachedAppTheme } from "@/features/settings";
import { installUiStorage } from "@/shared/lib/uiStorage";
import { loadServerChoice } from "@/api/deployment/serverChoice";
installExternalLinkRouting();
initializeHostAgentsRuntime();
applyCachedAppTheme();
installUiStorage();
if (import.meta.env.DEV || import.meta.env.VITE_MISTY_DEBUG === "1") {
  void import("@/shared/platform/clientDebug").then(({ installClientDebugging }) => {
    installClientDebugging();
  });
}
const root = ReactDOM.createRoot(document.getElementById("root") as HTMLElement);
export const startup = bootstrap();
async function bootstrap() {
  const appModules = Promise.all([
    import("@/desktop/shell/DesktopApp"),
    import("@/styles/styles.css"),
  ]);
  void import("@/desktop/shell/DesktopLayout").catch(() => undefined);
  await loadServerChoice();
  const [{ App }] = await appModules;
  root.render(
    <AppErrorBoundary>
      <App />
    </AppErrorBoundary>,
  );
}
