// The chat and terminal screens. They stay out of `index.ts`, so a window loads them only when it opens one.
export { AgentWorkspaceFrame } from "./methods/AgentWorkspaceFrame";
export { DockedChat, DockedChats } from "./methods/DockedChats";
export { TerminalView } from "./context-panel/terminal/TerminalView";
