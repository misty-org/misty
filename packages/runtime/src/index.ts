/** What the app uses to work in a Space: live rooms, room transports and the tools agents call. */
export { createDirectSpaceClients } from "./api_client.js";
export type {
  ArtifactsClient,
  AutomationsClient,
  BotsClient,
  CalendarClient,
  DirectSpaceClients,
  MemoryClient,
  PagesClient,
  ProjectsClient,
  ServerApiOptions,
  SpacesClient,
  TeamsClient,
} from "./api_client.js";
export { MistyError } from "./errors.js";
export { openOtRoom } from "./ot_room.js";
export type { OtPeer, OtRoomClient } from "./ot_room.js";
export { FILE_META } from "./room.js";
export type { BridgeRoom } from "./bridge_room.js";
export { openRoomClient } from "./room_client.js";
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
export { decodeToolInput } from "./tools/structured_input.js";
export { CLOSE_CODES } from "./transport.js";
export type {
  OpenRequest,
  TokenSource,
  Transport,
  TransportConnection,
  TransportEvents,
} from "./transport.js";
export { webSocketTransport } from "./transport_websocket.js";
