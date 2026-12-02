// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.

import { performanceAPI } from "./native_api";
import type { PerformanceReport } from "./summary";

export async function exportPerformanceReport(
  report: PerformanceReport,
): Promise<"saved" | "cancelled"> {
  const filename = `misty-performance-${report.generatedAt.replace(/[^0-9TZ]/g, "-")}.json`;
  const content = JSON.stringify(report);
  const path = await performanceAPI.pickSavePath(filename);
  if (!path) return "cancelled";
  await performanceAPI.writeFile(path, content);
  return "saved";
}
