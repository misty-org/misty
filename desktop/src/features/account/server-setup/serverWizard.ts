import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { invoke } from "@api/native/invoke";

export type ServerWizardStep =
  | "start"
  | "server"
  | "domain"
  | "cloudflare"
  | "install"
  | "calls"
  | "recovery"
  | "owner";

/** Where somebody is with a server they set up from this computer. It never holds a token or a code. */
export interface ServerWizardProgress {
  /** What SSH uses: "root@203.0.113.5" or a name from the SSH settings. Empty until it is chosen. */
  address: string;
  hostname: string;
  ownerEmail: string;
  step: ServerWizardStep;
  done: ServerWizardStep[];
  version: string;
  updatedAt: number;
}

export interface TokenPermission {
  scope: "Account" | "Zone";
  name: string;
  level: "Read" | "Edit";
  why: string;
}

export interface ServerPort {
  port: number;
  protocol: "tcp" | "udp";
  why: string;
}

export interface ServerWizardState {
  /** Newest first. */
  saved: ServerWizardProgress[];
  /** The Cloudflare page where the token is made. */
  tokenUrl: string;
  tokenPermissions: TokenPermission[];
  ports: ServerPort[];
}

export interface ServerWizardProblem {
  what: string;
  fix: string;
}

export interface ServerWizardCheck<Facts> {
  ok: boolean;
  problems: ServerWizardProblem[];
  facts: Facts;
}

export interface ServerWizardDone {
  ok: boolean;
  problems: ServerWizardProblem[];
  version: string;
  url: string;
}

export interface HostKey {
  type: string;
  fingerprint: string;
}

/** What each check answers with, by the step it is for. */
export interface CheckFacts {
  server: {
    os: string;
    arch: string;
    cpus: number;
    memoryMb: number;
    diskFreeGb: number;
    admin: boolean;
    docker: string | null;
    compose: string | null;
    installed: boolean;
    /** Set only while this computer doesn't know the server yet. */
    hostKey: HostKey | null;
  };
  domain: { domain: string | null; nameServers: string[]; onCloudflare: boolean };
  cloudflare: {
    zone: string | null;
    permissions: { name: string; ok: boolean }[];
    storageOn: boolean;
    writeChecked: boolean;
  };
  calls: {
    ports: { port: number; protocol: "tcp" | "udp"; state: "open" | "closed" | "unknown" }[];
  };
  health: {
    version: string;
    latest: string;
    updateAvailable: boolean;
    diskFreeGb: number;
    services: { id: string; name: string; ok: boolean; detail: string }[];
  };
}

export interface CheckInput {
  server: { address: string };
  domain: { hostname: string };
  cloudflare: { hostname: string; token: string };
  calls: { address: string };
  health: { address: string };
}

export type ServerCheckStep = keyof CheckFacts;

export type ServerWizardAction = "install" | "update" | "backup" | "google";
export type ServerWizardStage =
  | "server"
  | "docker"
  | "code"
  | "settings"
  | "backup"
  | "start"
  | "connect";

export interface ServerWizardEvent {
  address: string;
  action: ServerWizardAction;
  step: ServerWizardStage;
  line: string | null;
  done: boolean;
  ok: boolean;
}

/**
 * The server wizard's commands. This computer does the work over SSH, so whatever is typed here goes
 * straight to the person's own server. A failed command rejects with one sentence to show as it is.
 */
export const serverWizard = {
  state: () => invoke<ServerWizardState>("server_wizard_state"),
  save: (progress: ServerWizardProgress) =>
    invoke<ServerWizardProgress[]>("server_wizard_save", { progress }),
  forget: (address: string) => invoke<ServerWizardProgress[]>("server_wizard_forget", { address }),
  check: <Step extends ServerCheckStep>(step: Step, input: CheckInput[Step]) =>
    invoke<ServerWizardCheck<CheckFacts[Step]>>("server_wizard_check", { step, input }),
  trust: (address: string, fingerprint: string) =>
    invoke<null>("server_wizard_trust", { address, fingerprint }),
  sshKey: (create: boolean) =>
    invoke<{ publicKey: string | null; path: string | null }>("server_wizard_ssh_key", { create }),
  /** An empty token keeps the one that is already on the server. */
  install: (server: { address: string; hostname: string; token: string }) =>
    invoke<ServerWizardDone>("server_wizard_install", { ...server }),
  recovery: (address: string) =>
    invoke<{ secret: string; hostname: string }>("server_wizard_recovery", { address }),
  saveRecovery: (address: string) =>
    invoke<{ path: string | null }>("server_wizard_recovery_save", { address }),
  ownerCode: (address: string) =>
    invoke<{ code: string; url: string; minutes: number }>("server_wizard_owner_code", { address }),
  google: (address: string, clientId: string, clientSecret: string) =>
    invoke<ServerWizardDone>("server_wizard_google", { address, clientId, clientSecret }),
  backup: (address: string) => invoke<ServerWizardDone>("server_wizard_backup", { address }),
  update: (address: string) => invoke<ServerWizardDone>("server_wizard_update", { address }),
};

export const onServerWizardEvent = (
  handle: (event: ServerWizardEvent) => void,
): Promise<UnlistenFn> =>
  listen<ServerWizardEvent>("misty://server-wizard", ({ payload }) => handle(payload));
