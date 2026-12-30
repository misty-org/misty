import "@/setup/feature_seams_desktop";
import "@/setup/settings_effects";
import "@/setup/settings_sections";
import { initializeHostAgentsRuntime } from "@/features/agents/host_agents_runtime";
import { installExternalLinkRouting } from "@/shared/platform/open_external_link";
import ReactDOM from "react-dom/client";
import { AppErrorBoundary } from "@/setup/AppErrorBoundary";
import { applyCachedAppTheme } from "@/features/settings";
import { installUiStorage } from "@/shared/lib/ui_storage";
import { loadServerChoice } from "@/api/deployment/server_choice";
installExternalLinkRouting();
initializeHostAgentsRuntime();
applyCachedAppTheme();
installUiStorage();
if (import.meta.env.DEV || import.meta.env.VITE_MISTY_DEBUG === "1") {
  void import("@/shared/platform/client_debug").then(({ installClientDebugging }) => {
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
