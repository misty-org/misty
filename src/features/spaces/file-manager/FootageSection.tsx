import { useEffect, useState } from "react";
import { Button, ListRow, notify, ProgressPill, RowGroupSection, Surface, Text } from "@misty/ui";
import { useToolStore } from "@/features/tools";
import { disk, footageApi, type FootageInfo } from "@/features/files";
import { extensionOf, messageOf } from "./format";

const VIDEOS = new Set("mp4 m4v mov webm mkv avi mpg mpeg mts m2ts".split(" "));

export const isFootage = (name: string) => VIDEOS.has(extensionOf(name));

function clock(seconds: number) {
  const whole = Math.max(0, Math.floor(seconds));
  const minutes = Math.floor(whole / 60);
  const rest = String(whole % 60).padStart(2, "0");
  return minutes >= 60
    ? `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")}:${rest}`
    : `${minutes}:${rest}`;
}

type Work = "shots" | "proxy" | "timeline";

export function FootageSection({ path, settled }: { path: string; settled: boolean }) {
  const [info, setInfo] = useState<FootageInfo | null>(null);
  const [working, setWorking] = useState<Work | null>(null);
  const [round, setRound] = useState(0);
  const coming = useToolStore((state) => state.progress.ffmpeg);

  useEffect(() => {
    setInfo(null);
    if (!settled) return;
    let live = true;
    void footageApi.info(path).then(
      (found) => live && setInfo(found),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [path, settled, round]);

  if (!info) return null;

  const run = async (work: Work, failed: string) => {
    setWorking(work);
    try {
      if (work === "shots") await footageApi.findShots(path);
      if (work === "proxy") await footageApi.makeProxy(path);
      if (work === "timeline") {
        const written = await footageApi.exportTimeline(path);
        notify({
          message: "The timeline is beside the video.",
          action: written[0]
            ? { label: "Show", onSelect: () => void disk.reveal(written[0]).catch(() => undefined) }
            : undefined,
        });
      }
      setRound((n) => n + 1);
    } catch (cause) {
      notify({ message: messageOf(cause, failed), tone: "error" });
    } finally {
      setWorking(null);
    }
  };

  if (!info.ready)
    return (
      <RowGroupSection title="Footage">
        <ListRow
          label="FFmpeg"
          description="Footage tools run on it, on this computer"
          trailing={
            coming ? (
              <ProgressPill
                size="sm"
                label="Downloading FFmpeg"
                value={coming.total ? coming.received / coming.total : undefined}
                widthOf={["Get"]}
              />
            ) : (
              <Button
                size="sm"
                variant="get"
                onClick={() =>
                  void useToolStore
                    .getState()
                    .install("ffmpeg")
                    .then((done) => done && setRound((n) => n + 1))
                }
              >
                Get
              </Button>
            )
          }
        />
      </RowGroupSection>
    );

  const shots = info.shots ?? [];
  return (
    <RowGroupSection title="Footage">
      <ListRow
        label="Shots"
        description={info.shots ? `${shots.length} found` : "Not found yet"}
        trailing={
          <Button
            size="sm"
            disabled={working !== null}
            onClick={() => void run("shots", "The shots couldn't be found.")}
          >
            {info.shots ? "Find again" : "Find"}
          </Button>
        }
      />
      <ListRow
        label="Proxy"
        description={info.proxy ? "A 720p copy previews play" : "A 720p copy for smooth previews"}
        trailing={
          info.proxy ? undefined : (
            <Button
              size="sm"
              disabled={working !== null}
              onClick={() => void run("proxy", "The proxy couldn't be made.")}
            >
              Make
            </Button>
          )
        }
      />
      <ListRow
        label="Timeline"
        description="The shots as FCPXML and EDL, beside the video"
        trailing={
          <Button
            size="sm"
            disabled={working !== null || !shots.length}
            onClick={() => void run("timeline", "The timeline couldn't be saved.")}
          >
            Export
          </Button>
        }
      />
      {shots.some((shot) => shot.frame) ? (
        <div className="grid grid-cols-3 gap-2 p-2">
          {shots
            .filter((shot) => shot.frame)
            .map((shot) => (
              <div key={shot.start} className="grid gap-1">
                <Surface tone="card" radius="md" className="aspect-video overflow-hidden">
                  <img
                    src={shot.frame ?? undefined}
                    alt={`Shot at ${clock(shot.start)}`}
                    className="size-full object-cover"
                  />
                </Surface>
                <Text size="meta" tone="muted">
                  {clock(shot.start)}
                </Text>
              </div>
            ))}
        </div>
      ) : null}
    </RowGroupSection>
  );
}
