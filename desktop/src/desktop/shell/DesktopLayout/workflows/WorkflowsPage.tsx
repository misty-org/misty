import { lazy } from "react";
import { ToolSuspense } from "@misty/ui";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import { AutomationsPage } from "../bots/AutomationsPage";
import { FilesPage } from "./pages/FilesPage";
import { HomePage } from "./pages/HomePage";
import { IntegrationsPage } from "./pages/IntegrationsPage";
import { KnowledgeBasePage } from "./pages/KnowledgeBasePage";
import { KnowledgePage } from "./pages/KnowledgePage";
import { LogsPage } from "./pages/LogsPage";
import { SecretsPage } from "./pages/SecretsPage";
import { TablePage } from "./pages/TablePage";
import { TablesPage } from "./pages/TablesPage";
import { useRunChatAnswers } from "./run_chat";
import { workflowsPlace, type WorkflowPlace } from "./workflow_paths";

const WorkflowEditorPage = lazy(() =>
  import("./WorkflowEditorPage").then((m) => ({ default: m.WorkflowEditorPage })),
);

function Place({ view, id }: WorkflowPlace) {
  switch (view) {
    case "integrations":
      return <IntegrationsPage />;
    case "tables":
      return id ? <TablePage key={id} id={id} /> : <TablesPage />;
    case "files":
      return <FilesPage />;
    case "knowledge":
      return id ? <KnowledgeBasePage key={id} id={id} /> : <KnowledgePage />;
    case "secrets":
      return <SecretsPage />;
    case "logs":
      return <LogsPage at={id} />;
    default:
      return <HomePage id={id} />;
  }
}

/** The Automations page: workflows, what they use and what they did. */
export function WorkflowsPage({ route, tabId }: { route: string; tabId: string }) {
  const { view, id } = workflowsPlace(route);
  useRunChatAnswers();
  // What each Bot does by itself is kept on its Bot, not among the workflows.
  if (view === "bots") return <AutomationsPage route={route} />;
  if (view === "workflow" && id)
    return (
      <ToolSuspense label="Opening the workflow" what="the workflow">
        <WorkflowEditorPage key={id} id={id} tabId={tabId} />
      </ToolSuspense>
    );
  return (
    <>
      <PageTitle tabId={tabId} />
      <Place view={view} id={id} />
    </>
  );
}

/** Only while no workflow is open, since that gives the tab its own name. */
function PageTitle({ tabId }: { tabId: string }) {
  useWorkspaceViewTitleSafe(tabId, "Automations");
  return null;
}
