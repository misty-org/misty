import {
  remoteArrange,
  remoteArrangePlan,
  type Arrangement,
  type MergePolicy,
  type OrganizeBy,
  type Period,
} from "@misty/work/files/remote_tools";
import { jobsDone } from "@misty/work/files/remote_transfers";
import { isComputer } from "../computer_source";
import { run } from "../copy_list";
import { plainName } from "../file_words";
import { FilesProblem, type FileSource, type OpenPlace, type PhoneFile } from "../source";
import { filesIn, folderAt, growAll, stopIf, type Grown } from "./walk";

export type ArrangeMove = { from: string; to: string; name: string; replace: boolean };
/** What sorting a folder out would do. `moves` can be only the first of `count`. */
export type ArrangeView = { moves: readonly ArrangeMove[]; count: number; skipped: number; trashAfter: readonly string[]; go: () => void };

const kinds: Record<string, string> = Object.fromEntries(
  Object.entries({
    Pictures: "jpg jpeg png gif webp heic heif tif tiff bmp avif svg raw dng cr2 cr3 nef arw",
    Videos: "mp4 m4v mov mkv webm avi",
    Audio: "mp3 m4a aac flac wav ogg opus aif aiff",
    Documents: "pdf doc docx pages odt rtf txt md xls xlsx numbers csv ppt pptx key",
    Archives: "zip tar gz tgz 7z rar dmg iso",
  }).flatMap(([kind, endings]) => endings.split(" ").map((ending) => [ending, kind])),
);

/** The folder a file goes to, by the names a computer's Files gives them. */
export function sortedInto(file: PhoneFile, by: OrganizeBy, period: Period) {
  const cut = file.name.lastIndexOf(".");
  const extension = cut < 0 ? "" : file.name.slice(cut + 1);
  if (by === "kind") return kinds[extension.toLowerCase()] ?? "Other";
  if (by === "extension") return cut > 0 ? extension.toUpperCase() : "No extension";
  if (!file.modifiedAt) return "Undated";
  const at = new Date(file.modifiedAt);
  const two = (part: number) => String(part).padStart(2, "0");
  return [String(at.getFullYear()), two(at.getMonth() + 1), two(at.getDate())].slice(0, period === "year" ? 1 : period === "month" ? 2 : 3).join("-");
}

const join = (folder: string, name: string) => (folder === "/" ? `/${name}` : `${folder}/${name}`);

type Step = { file: PhoneFile; to: string; over?: PhoneFile };
type Steps = { steps: Step[]; skipped: number; after: PhoneFile[] };

export function mergeSteps(from: Grown, to: Grown | undefined, into: string, policy: MergePolicy): Steps {
  const all: Steps = { steps: [], skipped: 0, after: [] };
  const held = new Map(to?.inside.map((item) => [plainName(item.file.name), item]));
  for (const item of from.inside) {
    const there = held.get(plainName(item.file.name));
    if (item.file.folder) {
      // A folder meets the one with its name. Where a file has the name, the folder gets a number.
      if (there && !there.file.folder) all.steps.push({ file: item.file, to: into });
      else if (!there) all.steps.push({ file: item.file, to: into });
      else {
        const deeper = mergeSteps(item, there, there.file.path, policy);
        all.steps.push(...deeper.steps);
        all.skipped += deeper.skipped;
      }
    } else if (!there || there.file.folder || policy === "keep-both") all.steps.push({ file: item.file, to: into });
    else if (policy === "skip" || (policy === "keep-newer" && item.file.modifiedAt <= there.file.modifiedAt)) all.skipped++;
    else all.steps.push({ file: item.file, to: into, over: there.file });
  }
  return all;
}

async function stepsOf(source: FileSource, arrangement: Arrangement, signal: AbortSignal): Promise<Steps> {
  if (arrangement.how === "organize") {
    const { dir, by, period } = arrangement;
    const files = (await source.list(dir, signal)).filter((file) => !file.folder && !file.readOnly);
    return { steps: files.map((file) => ({ file, to: join(dir, sortedInto(file, by, period)) })), skipped: 0, after: [] };
  }
  if (arrangement.how === "flatten") {
    const { dir } = arrangement;
    const { inside } = await growAll(source, folderAt(dir, dir), signal);
    const folders = inside.filter(({ file }) => file.folder && !file.readOnly);
    return { steps: folders.flatMap(filesIn).map((file) => ({ file, to: dir })), skipped: 0, after: folders.map(({ file }) => file) };
  }
  const { path, into, policy } = arrangement;
  if (`${into}/`.startsWith(`${path}/`) || `${path}/`.startsWith(into === "/" ? "/" : `${into}/`))
    throw new FilesProblem("into_itself", "A folder can't be merged into itself or a folder inside it.");
  const folder = folderAt(path, path.split("/").pop()!);
  const [from, to] = await Promise.all([growAll(source, folder, signal), growAll(source, folderAt(into, into), signal)]);
  return { ...mergeSteps(from, to, into, policy), after: [folder] };
}

/** Whether nothing is left in a folder but folders. Whatever is hidden counts as something. */
async function isEmpty(source: FileSource, folder: PhoneFile): Promise<boolean> {
  for (const item of await source.list(folder.path, undefined, { hidden: true })) if (!item.folder || !(await isEmpty(source, item))) return false;
  return true;
}

const titles = {
  organize: { doing: "Organizing", done: "Organized", failed: "organize" },
  flatten: { doing: "Flattening", done: "Flattened", failed: "flatten" },
  merge: { doing: "Merging", done: "Merged", failed: "merge" },
};

/** Looks at what sorting a folder out would do, without doing any of it. `name` is what the folder is called. */
export async function planArrange({ place, source }: OpenPlace, arrangement: Arrangement, name: string, signal: AbortSignal): Promise<ArrangeView> {
  const words = titles[arrangement.how];
  const labels = { doing: `${words.doing} “${name}”`, done: `${words.done} “${name}”`, failed: `Couldn't ${words.failed} “${name}”` };
  if (isComputer(source)) {
    const { computer } = source;
    const plan = await source.say(remoteArrangePlan(computer.id, arrangement), signal);
    return {
      ...plan,
      go: () => {
        run({
          labels, places: [place.id], here: false, alone: true,
          act: async (progress, stop) => {
            const { job } = await source.say(remoteArrange(computer.id, arrangement, plan.mark));
            await source.say(jobsDone(computer.id, [job], progress, stop), stop).catch((error: unknown) => {
              // The folder isn't what the plan was made for any more, so the same plan can't be tried again.
              throw error instanceof FilesProblem ? new FilesProblem(error.code, error.message, null) : error;
            });
          },
        });
      },
    };
  }
  const { steps, skipped, after } = await stepsOf(source, arrangement, signal);
  return {
    moves: steps.slice(0, 200).map(({ file, to, over }) => ({ from: file.path, to, name: file.name, replace: Boolean(over) })),
    count: steps.length,
    skipped,
    trashAfter: after.map(({ path }) => path),
    go: () => {
      const left = [...steps];
      const made = new Set<string>();
      const folderFor = async (path: string) => {
        if (made.has(path) || arrangement.how !== "organize") return;
        const { dir } = arrangement;
        const wanted = path.slice(path.lastIndexOf("/") + 1);
        const there = (await source.list(dir, undefined, { hidden: true })).find((item) => plainName(item.name) === plainName(wanted));
        if (there && !there.folder) throw new FilesProblem("name", `A file here is already called “${wanted}”. Rename it first.`);
        if (!there) await source.createFolder?.(dir, wanted);
        made.add(path);
      };
      run({
        labels, places: [place.id], here: Boolean(source.far), alone: false, rests: true,
        act: async (progress, stop, rest) => {
          const { put } = source;
          if (!put) throw new FilesProblem("failed", "Files here can't be moved.");
          while (left[0]) {
            await rest();
            stopIf(stop);
            progress(steps.length - left.length, steps.length, "files");
            const { file, to, over } = left[0];
            await folderFor(to);
            await put([file], to, "move", undefined, stop, over ? new Map([[file.path, over]]) : undefined);
            left.shift();
          }
          // Only what is empty by now goes, so nothing that was left out goes with it.
          for (const folder of after) if (source.remove && (await isEmpty(source, folder))) await source.remove([folder]);
        },
      });
    },
  };
}
