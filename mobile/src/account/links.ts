import { Linking } from "react-native";

const site = "https://mistysys.com";
export const links = {
  terms: `${site}/terms`,
  privacy: `${site}/privacy`,
  license: `${site}/license`,
  download: `${site}/download`,
  support: "mailto:support@mistysys.com",
  security: "mailto:security@mistysys.com",
} as const;

export const openLink = (link: keyof typeof links) => Linking.openURL(links[link]);
