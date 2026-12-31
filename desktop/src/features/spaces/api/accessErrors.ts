import { SpaceRequestError } from "./api";
import { notifyAPISessionInvalid } from "@/api/client/session";

export function notifyAccountSessionInvalid(): void {
  notifyAPISessionInvalid();
}

export function isInaccessibleSpaceError(error: unknown): boolean {
  return error instanceof SpaceRequestError && (error.status === 403 || error.status === 404);
}
