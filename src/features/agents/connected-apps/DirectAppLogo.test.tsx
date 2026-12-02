import { cleanup, fireEvent, render, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ icon: vi.fn() }));
vi.mock("./direct_api", () => ({ directAppsAPI: { icon: mocks.icon } }));

import { DirectAppLogo } from "./DirectAppLogo";

afterEach(cleanup);

describe("DirectAppLogo", () => {
  it("shows an app's own icon, fetched once and kept", async () => {
    mocks.icon.mockResolvedValue("data:image/png;base64,AAA");
    const first = render(
      <DirectAppLogo app="acme" name="Acme" icon="https://acme.test/icon.png" />,
    );
    await waitFor(() =>
      expect(first.container.querySelector("img")?.getAttribute("src")).toBe(
        "data:image/png;base64,AAA",
      ),
    );
    render(<DirectAppLogo app="acme" name="Acme" icon="https://acme.test/icon.png" />);
    render(<DirectAppLogo app="acme" name="Acme" icon="https://acme.test/icon.png" />);
    expect(mocks.icon).toHaveBeenCalledTimes(1);
  });

  it("falls back to the name's initial when the icon can't load or breaks", async () => {
    mocks.icon.mockRejectedValueOnce(new Error("404"));
    const missing = render(
      <DirectAppLogo app="zeta" name="Zeta" icon="https://zeta.test/missing.png" />,
    );
    await waitFor(() => expect(mocks.icon).toHaveBeenCalledWith("https://zeta.test/missing.png"));
    expect(missing.container.querySelector("img")).toBeNull();
    expect(missing.container.textContent).toContain("Z");
    cleanup();
    mocks.icon.mockResolvedValueOnce("https://beta.test/logo.png");
    const broken = render(<DirectAppLogo app="beta" name="Beta" icon="https://beta.test/icon" />);
    await waitFor(() => expect(broken.container.querySelector("img")).toBeTruthy());
    fireEvent.error(broken.container.querySelector("img")!);
    expect(broken.container.querySelector("img")).toBeNull();
    expect(broken.container.textContent).toContain("B");
  });

  it("uses a known brand's mark without fetching", () => {
    mocks.icon.mockClear();
    render(<DirectAppLogo app="github" name="GitHub" icon="https://github.test/icon" />);
    expect(mocks.icon).not.toHaveBeenCalled();
  });
});
