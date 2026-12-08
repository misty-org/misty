// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.

import { invoke } from "@/native/invoke";

export interface CliVersionStatus {
  engine: string;
  installed: boolean;
  localVersion: string | null;
}

export interface CliSignInStatus {
  engine: string;
  installed: boolean;
  signedIn: boolean | null;
  detail: string | null;
}

export const cliAPI = {
  status: (engine: string) => invoke<CliVersionStatus>("engine_cli_status", { engine }),
  signedIn: (engine: string) => invoke<CliSignInStatus>("engine_cli_signed_in", { engine }),
};
