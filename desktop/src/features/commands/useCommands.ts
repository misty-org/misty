import { registerBuiltinCommands } from "./builtins";
import { commandRegistry, useRegistry, type CommandDef } from "./commandRegistry";

let builtinsRegistered = false;

export function useCommands(): readonly CommandDef[] {
  if (!builtinsRegistered) {
    builtinsRegistered = true;
    registerBuiltinCommands();
  }
  return useRegistry(commandRegistry);
}
