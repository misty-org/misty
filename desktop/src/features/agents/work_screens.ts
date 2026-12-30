// The chat and terminal screens. They stay out of `index.ts`, so a window loads them only when it opens one.
export { AgentWorkspaceFrame } from "./methods/AgentWorkspaceFrame";
export { TerminalView } from "./context-panel/terminal/TerminalView";
export { AutobuildDialog } from "./workflows/AutobuildDialog";
export { DebateDialog } from "./workflows/DebateDialog";
