import { invoke } from "@api/native/invoke";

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
