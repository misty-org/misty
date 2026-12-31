export function platformLabel(platform: string): string {
  switch (platform.toLowerCase()) {
    case "ios":
      return "iPhone or iPad";
    case "android":
      return "Android";
    default:
      return platform || "Mobile";
  }
}
