import { cliManageAPI, notifyCliManageChanged } from "@api/native/cliManage";
import { notifyCliConfigChanged } from "@features/agents/engine-config/channels/providers";

/** Installs an agent program, or brings it to a version, and tells everything that lists it. */
export async function installCli(engine: string, version = "latest") {
  const result = await cliManageAPI.install(engine, version);
  notifyCliManageChanged();
  notifyCliConfigChanged();
  return result;
}
