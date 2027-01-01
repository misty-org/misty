/** Misty agent kit: tool catalog/router, MCP Apps, canvas, workflows, and browser CDP harness. */
export {
  ACTION_CATALOG,
  PERMANENTLY_DISALLOWED_ACTIONS,
  VALID_DESKTOP_PAGES,
  WINDOW_ACTIONS,
  WRITABLE_SETTING_ALLOWLIST,
  getCatalogAction,
  isPermanentlyDisallowed,
  requireCatalogAction,
  validateDomainsAgainstCatalog,
} from "./tools/catalog.js";
export type {
  ActionCatalogDocument,
  CatalogActionSpec,
  WindowAction,
} from "./tools/catalog.js";
export { WINDOW_ACTION_HANDLERS, createMistyToolRouter } from "./tools/domains.js";
export type {
  AppControlHost,
  MistyToolContext,
  NativeDomainHandler,
  NativeDomainName,
  WindowActionHandler,
} from "./tools/domains.js";
export { jsonResult, textResult } from "./tools/router.js";
export type { DomainRouter } from "./tools/router.js";
export { decodeToolInput } from "./tools/structuredInput.js";
