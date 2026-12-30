import { Linking } from "react-native";

const site = "https://mistysys.com";
export const links = {
  terms: `${site}/terms`,
  privacy: `${site}/privacy`,
  license: `${site}/license`,
  source: "https://github.com/misty-org/misty",
  download: `${site}/download`,
  support: "mailto:support@mistysys.com",
  security: "mailto:security@mistysys.com",
} as const;

export const openLink = (link: keyof typeof links) => Linking.openURL(links[link]);

/** Opens a pre-filled GitHub issue draft with a unique Report ID from the mobile app. */
export const openProblemReportDraft = (summary = "") => {
  const now = new Date();
  const reportId = `MST-MOB-${now.getFullYear()}${String(now.getMonth() + 1).padStart(2, "0")}${String(now.getDate()).padStart(2, "0")}-${Math.random().toString(36).slice(2, 6).toUpperCase()}`;
  const title = `[mobile] ${summary.trim() || "Problem report"} (${reportId})`;
  const body = `Report ID: \`${reportId}\`\nPlatform: Misty Mobile\n\n### Description\n(Describe what happened)\n`;
  return Linking.openURL(
    `${links.source}/issues/new?title=${encodeURIComponent(title)}&body=${encodeURIComponent(body)}`,
  );
};
