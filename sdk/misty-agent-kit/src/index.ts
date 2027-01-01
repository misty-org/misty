/** Misty agent kit: the tool catalog and its router. Everything else is imported by its own path. */
export {
  ACTION_CATALOG,
  VALID_DESKTOP_PAGES,
  WINDOW_ACTIONS,
  WRITABLE_SETTING_ALLOWLIST,
  requireCatalogAction,
} from "./tools/catalog.js";
export type { WindowAction } from "./tools/catalog.js";
export { WINDOW_ACTION_HANDLERS, createMistyToolRouter } from "./tools/domains.js";
export type {
  AppControlHost,
  MistyToolContext,
  NativeDomainHandler,
  WindowActionHandler,
} from "./tools/domains.js";
export { jsonResult, textResult } from "./tools/router.js";
export type { DomainRouter } from "./tools/router.js";
