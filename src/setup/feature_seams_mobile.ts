import { blankOfficeBytes } from "@misty/ui";
import { blankOfficeFilesPort } from "@/features/spaces";
import { canvasNativeRoutesPort, handleLinks } from "@/features/spaces/canvas";
import { botsPersistencePort, sessionsPersistencePort } from "@/features/sessions/persistence_port";
import {
  mobileServerBotsPersistence,
  mobileServerSessionsPersistence,
} from "@/features/sessions/server_persistence";

sessionsPersistencePort.provide(mobileServerSessionsPersistence);
botsPersistencePort.provide(mobileServerBotsPersistence);
canvasNativeRoutesPort.provide([handleLinks]);
blankOfficeFilesPort.provide({
  createBlankDocxBytes: () => blankOfficeBytes("docs"),
  createBlankXlsxBytes: () => blankOfficeBytes("sheets"),
  createBlankPptxBytes: () => blankOfficeBytes("slides"),
});
