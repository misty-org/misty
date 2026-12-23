import type { ComponentType } from "react";
import { createPort } from "@/shared/lib/seams";

interface EngineConfigHost {
  Markdown: ComponentType<{ children: string }>;
}

export const engineConfigHost = createPort<EngineConfigHost>("engine settings' host");
export { cliAPI } from "./clis/api";
