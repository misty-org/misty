import { readServerStatus, type ServerStatus } from "@misty/core/account/serverInfo";
import { APIRequestError } from "@api/client/errors";
import { apiRequest } from "@api/client/request";

/** Only the owner may read how the server is doing, so a refusal means somebody else owns it. */
export async function readOwnStatus(): Promise<{ status: ServerStatus | null }> {
  try {
    return { status: await readServerStatus(apiRequest) };
  } catch (error) {
    if (error instanceof APIRequestError && (error.status === 403 || error.status === 404))
      return { status: null };
    throw error;
  }
}
