import { File, Paths } from "expo-file-system";
import { currentApiBase, errorFromAnswer, server } from "@/state/server";
import * as engine from "../../../modules/session";

const picturePath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/avatar`;

/** Sends the middle of a picture as the Space's own, or takes the one it has away. */
export async function setSpacePicture(spaceId: string, uri?: string) {
  if (!uri) return void (await server(picturePath(spaceId), { method: "DELETE" }));
  const ready = new File(Paths.cache, "space-picture.png");
  await engine.cropPicture(uri, ready.uri, 512, 512);
  const answer = await engine.request(currentApiBase(), picturePath(spaceId), { method: "PUT", picture: ready.uri, seconds: 60 });
  if (answer.status >= 300) throw errorFromAnswer(answer);
}

export const setSpaceOutline = (spaceId: string, outline?: string) =>
  server(`${picturePath(spaceId)}/decoration`, { method: "PUT", body: JSON.stringify(outline ? { outline } : {}) });
