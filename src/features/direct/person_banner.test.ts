import { renderHook, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";

vi.mock("./api", () => ({ directApi: { personBanner: vi.fn() } }));

import { directApi } from "./api";
import { usePersonBanner } from "./person_banner";

const api = vi.mocked(directApi);

beforeEach(() => {
  api.personBanner.mockReset();
  URL.createObjectURL = vi.fn(() => "blob:banner");
});

it("shows nothing for someone with no banner, without asking", () => {
  const { result } = renderHook(() => usePersonBanner("ana"));
  expect(result.current).toBeNull();
  expect(api.personBanner).not.toHaveBeenCalled();
});

it("fetches a banner once per version and shares it", async () => {
  api.personBanner.mockResolvedValue(new Blob(["x"]));
  const first = renderHook(() => usePersonBanner("ana", 1));
  await waitFor(() => expect(first.result.current).toBe("blob:banner"));
  const second = renderHook(() => usePersonBanner("ana", 1));
  await waitFor(() => expect(second.result.current).toBe("blob:banner"));
  expect(api.personBanner).toHaveBeenCalledTimes(1);
});

it("treats an empty picture as no banner", async () => {
  api.personBanner.mockResolvedValue(new Blob([]));
  const { result } = renderHook(() => usePersonBanner("ben", 2));
  await waitFor(() => expect(api.personBanner).toHaveBeenCalled());
  await Promise.resolve();
  expect(result.current).toBeNull();
});

it("asks again after a failed fetch", async () => {
  api.personBanner.mockRejectedValueOnce(new Error("offline"));
  const failed = renderHook(() => usePersonBanner("cy", 3));
  await waitFor(() => expect(api.personBanner).toHaveBeenCalledTimes(1));
  expect(failed.result.current).toBeNull();
  failed.unmount();
  api.personBanner.mockResolvedValue(new Blob(["x"]));
  const retried = renderHook(() => usePersonBanner("cy", 3));
  await waitFor(() => expect(retried.result.current).toBe("blob:banner"));
  expect(api.personBanner).toHaveBeenCalledTimes(2);
});
