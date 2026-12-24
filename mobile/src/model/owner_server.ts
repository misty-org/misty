import type { ServerRequest } from "@misty/work/conversation/conversations_api";
import { ownerFailureWords } from "@misty/work/owner_failures";
import { server, ServerError } from "./server";

/** The server's routes for what is the owner's own, whose failures come as a code without words. */
export const ownerServer: ServerRequest = async (path, init) => {
  try {
    return await server(path, init);
  } catch (reason) {
    if (!(reason instanceof ServerError)) throw reason;
    const words = ownerFailureWords(reason.code) ?? ownerFailureWords(reason.message);
    throw words ? new ServerError(words, reason.status, reason.code ?? reason.message) : reason;
  }
};
