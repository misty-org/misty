import { registerBuiltinCommands } from "./builtinCommands";
import { commandRegistry, useRegistry, type CommandDef } from "@shared/commands/commandRegistry";

let builtinsRegistered = false;

export function useCommands(): readonly CommandDef[] {
  if (!builtinsRegistered) {
    builtinsRegistered = true;
    registerBuiltinCommands();
  }
  return useRegistry(commandRegistry);
}
