import type { MapPoint, MediaFacts } from "@misty/work/files/media_facts";
import type * as Library from "expo-media-library";
import { Directory, File } from "expo-file-system";
import type { Located, PhoneFile, Progress } from "@/places/source";
import { privateFolder } from "./private_data";
import { problem } from "./problems";

/** Where each photo was taken as [latitude, longitude], or null for one that doesn't say. Photos is slow to ask again. */
type Known = Record<string, [number, number] | null>;
const kept = () => new File(new Directory(privateFolder, "files"), "located.json");

function readKnown(): Known {
  try {
    const file = kept();
    return file.exists ? (JSON.parse(file.textSync()) as Known) : {};
  } catch {
    return {};
  }
}

function keep(known: Known) {
  try {
    const file = kept();
    if (!file.parentDirectory.exists) file.parentDirectory.create({ intermediates: true });
    file.writeSync(JSON.stringify(known));
  } catch {
    // They are asked for again the next time.
  }
}

/** Photos asked about at once. */
const atOnce = 12;

/** Which of these photos say where they were taken. */
export async function locatedIn(files: readonly PhoneFile[], ask: (id: string) => Promise<MapPoint | null>, told: Progress, signal: AbortSignal): Promise<Located[]> {
  const before = readKnown();
  // A photo that is gone or can't be seen any more leaves the list with it.
  const known: Known = Object.fromEntries(files.flatMap(({ path }) => (path in before ? [[path, before[path]!]] : [])));
  const left = files.filter(({ path }) => !(path in known));
  try {
    for (let at = 0; at < left.length; at += atOnce) {
      if (signal.aborted) throw problem("stopped", "");
      told(files.length - left.length + at, files.length);
      await Promise.all(
        left.slice(at, at + atOnce).map(async ({ path }) => {
          // One that can't be read now is asked again later.
          const point = await ask(path).catch(() => undefined);
          if (point !== undefined) known[path] = point && [point.latitude, point.longitude];
        }),
      );
    }
  } finally {
    keep(known);
  }
  return files.flatMap((file) => {
    const point = known[file.path];
    return point ? [{ file, latitude: point[0], longitude: point[1] }] : [];
  });
}

const number = (value: unknown) => (typeof value === "number" && Number.isFinite(value) && value > 0 ? value : undefined);
const words = (value: unknown) => (typeof value === "string" && value.trim() ? value.trim() : undefined);
/** iOS keeps the camera's facts in groups, and Android all in one. */
const flat = (exif: Record<string, unknown>) =>
  Object.assign({}, exif, ...["{Exif}", "{TIFF}"].map((group) => (exif[group] && typeof exif[group] === "object" ? exif[group] : {}))) as Record<string, unknown>;

export async function photoFacts(asset: Library.Asset): Promise<MediaFacts> {
  const [info, place, exif] = await Promise.all([asset.getInfo(), asset.getLocation().catch(() => null), asset.getExif().catch(() => ({}))]);
  const said = flat(exif ?? {});
  const [make, model] = [words(said.Make), words(said.Model)];
  const time = number(Number(said.ExposureTime));
  const iso = Array.isArray(said.ISOSpeedRatings) ? said.ISOSpeedRatings[0] : (said.ISOSpeedRatings ?? said.PhotographicSensitivity);
  return {
    width: number(info.width),
    height: number(info.height),
    takenAt: info.creationTime ?? undefined,
    durationMs: info.duration ?? undefined,
    camera: model && make && !model.startsWith(make) ? `${make} ${model}` : (model ?? make),
    lens: words(said.LensModel),
    aperture: number(Number(said.FNumber)),
    iso: number(Number(iso)),
    exposure: time ? (time < 1 ? `1/${Math.round(1 / time)} s` : `${time} s`) : undefined,
    focalLength: number(Number(said.FocalLength)),
    ...(place ?? {}),
  };
}
