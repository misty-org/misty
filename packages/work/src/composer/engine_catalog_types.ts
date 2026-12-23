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
}
