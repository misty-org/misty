import { createHooks } from "@/shared/lib/seams";

// View-only intent. The explicit action that launched the terminal is responsible
// for checking the original scope and opening the shell with the native host.
export const showFloatingTerminal = createHooks<[scope: string]>();
