// Orca dashboard.toggle is user assigned, with no default on any platform.
import { command } from "./factory";

export const dashboardCommands = [
  command("dashboard.toggle", "Toggle agent dashboard", {
    description: "Review your agent threads and running Shells sessions in Workbench or Terminal.",
    category: "Agents",
    aliases: ["agent board", "status", "attention", "running", "kanban"],
    desktopOnly: true,
    allowInEditable: true,
  }),
];
