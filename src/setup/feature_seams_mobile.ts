import { blankOfficeBytes } from "@misty/ui";
import { blankOfficeFilesPort } from "@/features/spaces";

blankOfficeFilesPort.provide({
  createBlankDocxBytes: () => blankOfficeBytes("docs"),
  createBlankXlsxBytes: () => blankOfficeBytes("sheets"),
  createBlankPptxBytes: () => blankOfficeBytes("slides"),
});
