import { notify } from "@misty-ui/desktop";
import type { Block, Edge, ServiceInfo, Variable, Workflow } from "@misty/agent-kit/workflows";
import type { SpaceProjectWorkflow } from "@misty/core/tasks/projectTypes";
import { createDeviceSettingMap } from "@shared/lib/deviceSettingMap";
import { tasksAPI } from "@features/spaces";
import { editorFor } from "./workflowEditor";
import { createWorkflow } from "./workflowFiles";
import { asWorkflow, emptyWorkflow } from "./workflowGraph";
import { askHost, attempt, readWorkflow, type Account } from "./workflowHost";
import { openPlace } from "./workflowPaths";

export interface SharedWorkflowDefinition {
  blocks: Record<string, Block>;
  edges: Edge[];
  variables: Variable[];
  requiredSecrets: string[];
  requiredAccounts: string[];
}

export interface SharedWorkflowLink {
  spaceId: string;
  projectId: string;
  sharedWorkflowId: string;
  revision: number;
}

const SECRET_REF = /\{\{\s*([A-Za-z_]\w*)\s*\}\}/g;

const FORBIDDEN_CREDENTIAL_KEYS = new Set([
  "secret_value",
  "secretvalue",
  "access_token",
  "accesstoken",
  "refresh_token",
  "refreshtoken",
  "api_key",
  "apikey",
  "app_token",
  "apptoken",
  "password",
  "private_key",
  "privatekey",
]);

function collectSecretRefs(value: unknown, found: Set<string>) {
  if (typeof value === "string") {
    for (const match of value.matchAll(SECRET_REF)) {
      if (match[1]) found.add(match[1]);
    }
    return;
  }
  if (Array.isArray(value)) {
    for (const item of value) collectSecretRefs(item, found);
    return;
  }
  if (value && typeof value === "object") {
    for (const nested of Object.values(value)) collectSecretRefs(nested, found);
  }
}

function stripForbiddenKeys(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(stripForbiddenKeys);
  if (!value || typeof value !== "object") return value;
  const out: Record<string, unknown> = {};
  for (const [key, nested] of Object.entries(value)) {
    if (FORBIDDEN_CREDENTIAL_KEYS.has(key.toLowerCase().trim())) continue;
    out[key] = stripForbiddenKeys(nested);
  }
  return out;
}

function serviceOfBlock(block: Block, services?: readonly ServiceInfo[]): string {
  const fromCatalog = services?.find(
    (service) =>
      block.type === service.type ||
      block.type.startsWith(`${service.type}.`) ||
      block.type.startsWith(`${service.type}_`),
  );
  if (fromCatalog) return fromCatalog.type;
  if (block.type.includes(".")) return block.type.split(".")[0]!;
  return block.type;
}

/**
 * Produces a server-safe workflow definition for sharing in a Space Project.
 * Strips local account bindings, raw credential keys, and machine-local metadata while
 * preserving the workflow graph and declaring required secret/account slot names.
 */
export function sanitizeWorkflowForSharing(
  workflow: Pick<Workflow, "blocks" | "edges" | "variables">,
  services?: readonly ServiceInfo[],
): SharedWorkflowDefinition {
  const requiredSecrets = new Set<string>();
  const requiredAccounts = new Set<string>();
  const blocks: Record<string, Block> = {};

  for (const [id, block] of Object.entries(workflow.blocks ?? {})) {
    const cleanValues = stripForbiddenKeys(block.values ?? {}) as Record<string, unknown>;
    if (typeof cleanValues.account === "string" && cleanValues.account.trim()) {
      requiredAccounts.add(serviceOfBlock(block, services));
      cleanValues.account = "";
    }
    collectSecretRefs(cleanValues, requiredSecrets);
    blocks[id] = {
      ...block,
      values: cleanValues,
    };
  }

  const variables = (workflow.variables ?? []).map((variable) => {
    collectSecretRefs(variable.value, requiredSecrets);
    return { ...variable };
  });

  return {
    blocks,
    edges: (workflow.edges ?? []).map((edge) => ({ ...edge })),
    variables,
    requiredSecrets: [...requiredSecrets].sort(),
    requiredAccounts: [...requiredAccounts].sort(),
  };
}

/**
 * Binds a shared Space Project workflow definition onto this computer by matching declared
 * account slots to local accounts and reporting any missing local secrets or accounts.
 */
export function bindSharedWorkflowLocally(
  definition: Partial<SharedWorkflowDefinition>,
  localSecrets: readonly string[],
  localAccounts: readonly Account[],
  services?: readonly ServiceInfo[],
): {
  blocks: Record<string, Block>;
  edges: Edge[];
  variables: Variable[];
  missingSecrets: string[];
  missingAccounts: string[];
} {
  const secretSet = new Set(localSecrets);
  const missingSecrets = (definition.requiredSecrets ?? []).filter((name) => !secretSet.has(name));
  const missingAccountSet = new Set<string>();
  const blocks: Record<string, Block> = {};

  for (const [id, block] of Object.entries(definition.blocks ?? {})) {
    const values = { ...(block.values ?? {}) };
    if ("account" in values && (!values.account || typeof values.account === "string")) {
      const service = serviceOfBlock(block, services);
      const matching = localAccounts.filter((account) => account.service === service);
      if (matching.length === 1) {
        values.account = matching[0]!.id;
      } else if (matching.length === 0) {
        values.account = "";
        missingAccountSet.add(service);
      }
    }
    blocks[id] = { ...block, values };
  }

  for (const service of definition.requiredAccounts ?? []) {
    if (!localAccounts.some((account) => account.service === service)) {
      missingAccountSet.add(service);
    }
  }

  return {
    blocks,
    edges: (definition.edges ?? []).map((edge) => ({ ...edge })),
    variables: (definition.variables ?? []).map((variable) => ({ ...variable })),
    missingSecrets,
    missingAccounts: [...missingAccountSet].sort(),
  };
}

const sharedLinks = createDeviceSettingMap<Record<string, SharedWorkflowLink>>({
  scope: "workflows.shared-links.v1",
  normalize: (raw) => {
    if (!raw || typeof raw !== "object") return undefined;
    const out: Record<string, SharedWorkflowLink> = {};
    for (const [id, entry] of Object.entries(raw as Record<string, unknown>)) {
      if (!entry || typeof entry !== "object") continue;
      const value = entry as Partial<SharedWorkflowLink>;
      if (
        typeof value.spaceId === "string" &&
        typeof value.projectId === "string" &&
        typeof value.sharedWorkflowId === "string" &&
        typeof value.revision === "number"
      ) {
        out[id] = {
          spaceId: value.spaceId,
          projectId: value.projectId,
          sharedWorkflowId: value.sharedWorkflowId,
          revision: value.revision,
        };
      }
    }
    return out;
  },
});

export function useSharedWorkflowLinks(
  account: string,
): Readonly<Record<string, SharedWorkflowLink>> {
  return sharedLinks.useEntry(account) ?? {};
}

function setSharedWorkflowLink(account: string, localId: string, link: SharedWorkflowLink) {
  sharedLinks.set(account, (prev = {}) => ({ ...prev, [localId]: link }));
}

export async function shareWorkflowToProject(
  account: string,
  workflowId: string,
  spaceId: string,
  projectId: string,
  services?: readonly ServiceInfo[],
): Promise<SpaceProjectWorkflow | undefined> {
  return attempt(async () => {
    await editorFor(workflowId).save();
    const workflow = await readWorkflow(workflowId);
    const definition = sanitizeWorkflowForSharing(workflow, services);
    const created = await tasksAPI.createProjectWorkflow(spaceId, projectId, {
      name: workflow.name,
      description: workflow.description,
      definition_json: definition as unknown as Record<string, unknown>,
    });
    setSharedWorkflowLink(account, workflowId, {
      spaceId,
      projectId,
      sharedWorkflowId: created.id,
      revision: created.revision,
    });
    notify({ message: `Shared “${created.name}” to project (secrets stay local).` });
    return created;
  });
}

export async function pushWorkflowToShared(
  account: string,
  workflowId: string,
  link: SharedWorkflowLink,
  services?: readonly ServiceInfo[],
): Promise<SpaceProjectWorkflow | undefined> {
  return attempt(async () => {
    await editorFor(workflowId).save();
    const workflow = await readWorkflow(workflowId);
    const definition = sanitizeWorkflowForSharing(workflow, services);
    const updated = await tasksAPI.updateProjectWorkflow(
      link.spaceId,
      link.projectId,
      link.sharedWorkflowId,
      {
        name: workflow.name,
        description: workflow.description,
        definition_json: definition as unknown as Record<string, unknown>,
        revision: link.revision,
      },
    );
    setSharedWorkflowLink(account, workflowId, { ...link, revision: updated.revision });
    notify({ message: `Updated shared workflow “${updated.name}”.` });
    return updated;
  });
}

export async function openSharedProjectWorkflow(
  account: string,
  shared: SpaceProjectWorkflow,
  localSecrets: readonly string[],
  localAccounts: readonly Account[],
  services?: readonly ServiceInfo[],
): Promise<string | undefined> {
  return attempt(async () => {
    const links = sharedLinks.get(account) ?? {};
    const existingEntry = Object.entries(links).find(
      ([, link]) => link.sharedWorkflowId === shared.id && link.projectId === shared.project_id,
    );
    const def = shared.definition_json as Partial<SharedWorkflowDefinition>;
    const bound = bindSharedWorkflowLocally(def, localSecrets, localAccounts, services);

    let localId = existingEntry?.[0];
    if (localId && existingEntry?.[1]) {
      try {
        const current = await readWorkflow(localId);
        if (existingEntry[1].revision < shared.revision) {
          await askHost("save", {
            workflow: {
              ...current,
              name: shared.name,
              description: shared.description,
              blocks: bound.blocks,
              edges: bound.edges,
              variables: bound.variables,
            },
          });
          setSharedWorkflowLink(account, localId, {
            ...existingEntry[1],
            revision: shared.revision,
          });
        }
      } catch {
        localId = undefined;
      }
    }

    if (!localId) {
      const base = asWorkflow(
        {
          name: shared.name,
          description: shared.description,
          blocks: bound.blocks,
          edges: bound.edges,
          variables: bound.variables,
        },
        emptyWorkflow(shared.name),
      );
      localId = await createWorkflow(base);
      setSharedWorkflowLink(account, localId, {
        spaceId: shared.space_id,
        projectId: shared.project_id,
        sharedWorkflowId: shared.id,
        revision: shared.revision,
      });
    }

    openPlace({ view: "workflow", id: localId });
    if (bound.missingSecrets.length > 0 || bound.missingAccounts.length > 0) {
      const parts: string[] = [];
      if (bound.missingAccounts.length > 0)
        parts.push(`accounts (${bound.missingAccounts.join(", ")})`);
      if (bound.missingSecrets.length > 0)
        parts.push(`secrets (${bound.missingSecrets.join(", ")})`);
      notify({
        message: `Connect your local ${parts.join(" and ")} before running “${shared.name}”.`,
        action: {
          label: "Accounts & secrets",
          onSelect: () => openPlace({ view: "accounts" }),
        },
      });
    }
    return localId;
  });
}
