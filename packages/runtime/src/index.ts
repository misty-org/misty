/** What the app uses to work in a Space: live rooms, room transports and the tools agents call. */
export { joinAsAgent } from "./agents.js";
export type { AgentInRoom } from "./agents.js";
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
  WRITABLE_SETTING_ALLOWLIST,
  getCatalogAction,
  isPermanentlyDisallowed,
  validateDomainsAgainstCatalog,
} from "./tools/catalog.js";
export type { ActionCatalogDocument, CatalogActionSpec } from "./tools/catalog.js";
export { createMistyToolRouter } from "./tools/domains.js";
export type {
  AppControlHost,
  DraftMessageOptions,
  EditorDomainName,
  EditorHandler,
  MistyToolContext,
  NativeDomainHandler,
  NativeDomainName,
} from "./tools/domains.js";
export { jsonResult, paginate, textResult } from "./tools/router.js";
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
