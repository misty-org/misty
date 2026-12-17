// Adapted from T3 Code threadDetailsItems.ts and ThreadDetailsMachineLoad.tsx (3230a8a3, MIT).
// Copyright (c) 2026 T3 Tools Inc. See NOTICE.
import { useEffect, useRef, useState } from "react";
import { ActivityMachineLoad } from "@misty/ui";
import { readHostResources, type HostResources } from "@/native/host_resources";
import { formatBytes } from "@/shared/lib/format";
import { hasTauriInternals } from "@/shared/platform/tauri";

function usageRows({ cpuCount, cpuPercent, memoryUsed, memoryTotal, disk }: HostResources) {
  const rows = [
    {
      label: "CPU",
      share: cpuPercent / 100,
      detail: cpuCount === 1 ? "1 logical processor" : cpuCount + " logical processors",
    },
    {
      label: "Memory",
      share: memoryUsed / memoryTotal,
      detail: formatBytes(memoryUsed) + " of " + formatBytes(memoryTotal) + " in use",
    },
  ];
  if (disk)
    rows.push({
      label: "Disk",
      share: (disk.totalBytes - disk.freeBytes) / disk.totalBytes,
      detail:
        formatBytes(disk.freeBytes) +
        " free of " +
        formatBytes(disk.totalBytes) +
        " on Misty’s volume",
    });
  return rows;
}

export function ActivityLoad() {
  const section = useRef<HTMLElement>(null);
  const [sample, setSample] = useState<HostResources | null>();
  useEffect(() => {
    const node = section.current;
    if (!node || !hasTauriInternals()) {
      setSample(null);
      return;
    }
    let visible = typeof IntersectionObserver === "undefined";
    let generation = 0;
    let timer: number | undefined;
    const update = () => {
      const current = ++generation;
      window.clearTimeout(timer);
      setSample(undefined);
      if (!visible || document.visibilityState === "hidden") return;
      const read = async () => {
        const result = await readHostResources(true).catch(() => null);
        if (generation !== current) return;
        setSample(result);
        timer = window.setTimeout(read, 5000);
      };
      void read();
    };
    const observer = visible
      ? null
      : new IntersectionObserver((entries) => {
          const next = entries.at(-1)?.isIntersecting ?? false;
          if (visible === next) return;
          visible = next;
          update();
        });
    observer?.observe(node);
    document.addEventListener("visibilitychange", update);
    update();
    return () => {
      generation++;
      observer?.disconnect();
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", update);
    };
  }, []);

  return (
    <ActivityMachineLoad
      computer="This computer"
      sectionRef={section}
      rows={sample ? usageRows(sample) : []}
      unavailable={sample === null}
    />
  );
}
