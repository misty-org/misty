import { command } from "./factory";

export const composerCommands = [
  // Keep the call, Activity, Explorer and dotfile shortcuts available.
  command("modelPicker.toggle", "Toggle model picker", {
    category: "Agent composer",
    scope: "workspace",
    desktopOnly: true,
    description: "Choose a model in the focused agent composer.",
    mac: "Cmd+Option+Shift+M",
    windows: "Ctrl+Alt+Shift+M",
    allowInEditable: true,
  }),
  ...(["previous", "next"] as const).map((direction) => {
    const key = "Shift+Arrow" + (direction === "next" ? "Down" : "Up");
    return command("modelPicker." + direction + "Provider", "Show " + direction + " provider", {
      category: "Model picker",
      scope: "tool:model-picker",
      desktopOnly: true,
      allowShadowing: true,
      allowInEditable: true,
      description: "Filter a multi-provider model picker without selecting a model.",
      mac: "Cmd+" + key,
      windows: "Ctrl+" + key,
    });
  }),
];
