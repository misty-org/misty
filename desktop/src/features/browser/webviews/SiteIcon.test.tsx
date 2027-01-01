import { act, cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { deferred } from "@/tests/mocks/deferred";

const loader = vi.hoisted(() => ({ knownPageIcon: vi.fn(), loadPageIcon: vi.fn() }));
vi.mock("./siteIconLoader", () => loader);

import { SiteIcon } from "./SiteIcon";

afterEach(() => {
  cleanup();
  loader.knownPageIcon.mockReset();
  loader.loadPageIcon.mockReset();
});

it("shows an icon it already knows at once", () => {
  loader.knownPageIcon.mockReturnValue({ src: "data:icon", tone: "dark" });
  loader.loadPageIcon.mockReturnValue(new Promise(() => undefined));
  const { container } = render(<SiteIcon url="https://a.com/" />);
  const image = container.querySelector("img")!;
  expect(image.getAttribute("src")).toBe("data:icon");
  expect(image.dataset.tone).toBe("dark");
});

it("shows a globe until the icon arrives", async () => {
  const load = deferred<{ src: string; tone: string } | null>();
  loader.knownPageIcon.mockReturnValue(undefined);
  loader.loadPageIcon.mockReturnValue(load.promise);
  const { container } = render(<SiteIcon url="https://a.com/" icon="https://a.com/i.ico" />);
  expect(container.querySelector("img")).toBeNull();
  expect(container.querySelector("svg")).not.toBeNull();
  expect(loader.loadPageIcon).toHaveBeenCalledWith("https://a.com/", "https://a.com/i.ico");
  await act(async () => load.resolve({ src: "data:late", tone: "mixed" }));
  expect(container.querySelector("img")!.getAttribute("src")).toBe("data:late");
});

it("says when a site has no icon or its icon breaks", async () => {
  const onFailed = vi.fn();
  loader.knownPageIcon.mockReturnValue(null);
  loader.loadPageIcon.mockResolvedValue(null);
  render(<SiteIcon url="https://a.com/" onFailed={onFailed} />);
  expect(onFailed).toHaveBeenCalled();
  cleanup();
  onFailed.mockReset();
  loader.knownPageIcon.mockReturnValue({ src: "data:bad", tone: "mixed" });
  loader.loadPageIcon.mockResolvedValue({ src: "data:bad", tone: "mixed" });
  const { container } = render(<SiteIcon url="https://b.com/" onFailed={onFailed} />);
  await act(async () => undefined);
  fireEvent.error(container.querySelector("img")!);
  expect(onFailed).toHaveBeenCalled();
  expect(container.querySelector("img")).toBeNull();
});
