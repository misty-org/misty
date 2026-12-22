import { command } from "./factory";

export const navigationCommands = [
  ...(["Next", "Previous"] as const).map((direction) => {
    const key = direction === "Next" ? "F6" : "Shift+F6";
    return command(
      "workspace.focus" + direction,
      "Focus " + direction.toLowerCase() + " workspace area",
      {
        category: "Navigation",
        scope: "workspace",
        desktopOnly: true,
        allowInEditable: true,
        mac: key,
        macAlternate: "Cmd+" + key,
        windows: key,
        windowsAlternate: "Ctrl+" + key,
        description:
          "Move keyboard focus between the visible sidebar, panes, composer and side panel.",
      },
    );
  }),
];
