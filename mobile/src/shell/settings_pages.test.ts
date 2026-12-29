import { expect, it, vi } from "vitest";

vi.mock("./this_phone", () => ({ phoneWord: "phone" }));
vi.mock("lucide-react-native", () => {
  const Icon = () => null;
  return {
    Bell: Icon,
    Blocks: Icon,
    Cpu: Icon,
    ChartNoAxesCombined: Icon,
    CircleUser: Icon,
    Clock: Icon,
    FileDiff: Icon,
    HardDrive: Icon,
    Info: Icon,
    Monitor: Icon,
    Server: Icon,
    ShieldAlert: Icon,
    ShieldCheck: Icon,
    SunMoon: Icon,
    UserX: Icon,
    Users: Icon,
  };
});

import { hubPages, settingsPages } from "./settings_pages";

it("keeps device trust and recovery under Hub without duplicating them in Settings", () => {
  const settingsKeys = Object.keys(settingsPages);
  const hubKeys = Object.keys(hubPages);

  expect(settingsKeys).not.toContain("DeviceTrust");
  expect(settingsKeys).not.toContain("Recovery");
  expect(settingsKeys).not.toContain("Computers");

  expect(hubKeys).toContain("Computers");
  expect(hubKeys).toContain("DeviceTrust");
  expect(hubKeys).toContain("Recovery");
  expect(hubKeys).toContain("ServerStatus");

  const overlap = settingsKeys.filter((key) => hubKeys.includes(key));
  expect(overlap).toEqual([]);
});
