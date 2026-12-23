import { beginRequestTrace } from "./request_traces";
import { parseRetryAfter } from "./errors";
import { resolveAPIBase } from "@/api/deployment/api";
import { addRequestCorrelation } from "@/shared/platform/request_correlation";
import { APIRequestError, decodeAPIError } from "./errors";
import { httpRequest } from "./http";
import { deleteAPICachePrefix, mutationCachePrefix } from "@/api/cache/api_cache";
import {
  apiRequestCredentials,
  isAPISessionTransitioning,
  notifyAPISessionInvalid,
  readAPIAccountId,
  readAPIAuthToken,
  readAPISessionGeneration,
} from "./session";

const inFlightGetRequests = new Map<string, Promise<unknown>>();

export async function apiRequest<T = void>(path: string, init: RequestInit = {}): Promise<T> {
  const method = (init.method || "GET").toUpperCase();
  const canDeduplicate = method === "GET" && !init.body && !init.signal;

  if (canDeduplicate) {
    const generation = readAPISessionGeneration();
    const dedupKey = `${generation}:${path}`;
    const inFlight = inFlightGetRequests.get(dedupKey);
    if (inFlight) {
      return inFlight as Promise<T>;
    }

    const promise = (async () => {
      const { response, accountGeneration, finish } = await authenticatedResponse(path, init);
      const result = await responseBody<T>(response, finish);
      assertStableAPISession(accountGeneration);
      return result;
    })().finally(() => {
      if (inFlightGetRequests.get(dedupKey) === promise) {
        inFlightGetRequests.delete(dedupKey);
      }
    });

    inFlightGetRequests.set(dedupKey, promise);
    return promise;
  }

  const { response, accountGeneration, finish } = await authenticatedResponse(path, init);
  if (method !== "GET" && method !== "HEAD") {
    const account = readAPIAccountId();
    const prefix = mutationCachePrefix(path);
    if (account && prefix) void deleteAPICachePrefix(account, prefix);
  }
  const result = await responseBody<T>(response, finish);
  assertStableAPISession(accountGeneration);
  return result;
}

export async function apiResponse(path: string, init: RequestInit = {}): Promise<Response> {
  const { response, finish } = await authenticatedResponse(path, init);
  finish?.(response.status);
  return response;
}

async function responseBody<T>(
  response: Response,
  finish: ReturnType<typeof beginRequestTrace>,
): Promise<T> {
  try {
    const text = response.status === 204 ? "" : await response.text();
    const result = (text.trim() ? JSON.parse(text) : undefined) as T;
    finish?.(response.status);
    return result;
  } catch (error) {
    finish?.(error instanceof SyntaxError ? "Invalid response" : "Network error");
    throw error;
  }
}

async function authenticatedResponse(
  path: string,
  init: RequestInit,
): Promise<{
  response: Response;
  accountGeneration: number;
  finish: ReturnType<typeof beginRequestTrace>;
}> {
  const accountGeneration = readAPISessionGeneration();
  assertStableAPISession(accountGeneration);
  const [base, token] = await Promise.all([resolveRequiredAPIBase(), readAPIAuthToken(path)]);
  assertStableAPISession(accountGeneration);

  const headers = new Headers(init.headers);
  const generated = !headers.has("X-Request-ID");
  addRequestCorrelation(headers);
  const finish = generated
    ? beginRequestTrace(path, init.method || "GET", headers.get("X-Request-ID"))
    : undefined;
  const isFormData = typeof FormData !== "undefined" && init.body instanceof FormData;
  if (init.body && !isFormData && !headers.has("Content-Type"))
    headers.set("Content-Type", "application/json");
  if (token) headers.set("Authorization", `Bearer ${token}`);

  let response: Response;
  try {
    response = await httpRequest(`${base}${path}`, {
      credentials: apiRequestCredentials(),
      ...init,
      headers,
    });
  } catch (error) {
    finish?.(
      init.signal?.aborted || (error instanceof Error && error.name === "AbortError")
        ? "Canceled"
        : "Network error",
    );
    assertStableAPISession(accountGeneration);
    throw error;
  }
  assertStableAPISession(accountGeneration);

  if (!response.ok) {
    finish?.(response.status);
    const text = await response.text();
    assertStableAPISession(accountGeneration);
    if (response.status === 401 && !token && apiRequestCredentials() !== "omit")
      notifyAPISessionInvalid();
    const decoded = decodeAPIError(text);
    throw new APIRequestError(
      decoded.message,
      response.status,
      decoded.code,
      text,
      parseRetryAfter(response.headers.get("Retry-After")),
    );
  }
  return { response, accountGeneration, finish };
}

export async function resolveRequiredAPIBase(): Promise<string> {
  const base = await resolveAPIBase();
  if (!base) throw new Error("Misty server URL is not configured.");
  return base;
}

export function assertStableAPISession(generation: number): void {
  if (isAPISessionTransitioning() || generation !== readAPISessionGeneration()) {
    throw new APIRequestError("Wait for the account switch to finish.", 409, "account_changed");
  }
}
