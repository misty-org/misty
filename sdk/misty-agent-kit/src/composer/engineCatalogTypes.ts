import type { ListedCommand } from "./chatCommands";

export interface EngineCatalogItem {
  name: string;
  description: string;
  source: string;
  insert: string;
  argumentHint?: string;
}

export interface EngineCatalog {
  commands: EngineCatalogItem[];
  skills: EngineCatalogItem[];
  /** Misty's own commands, when another device asked. */
  misty?: ListedCommand[];
}
