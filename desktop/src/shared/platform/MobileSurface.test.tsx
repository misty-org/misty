import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { FormFactorProvider } from "@misty/ui";
import { withMobileAttachment } from "./MobileSurface";

afterEach(cleanup);

function SampleDesktopView({ label }: { label: string }) {
  return <div data-testid="desktop-view">{label}</div>;
}

const AttachedView = withMobileAttachment(SampleDesktopView, { title: "Projects" });

describe("withMobileAttachment", () => {
  it("passes through unchanged on desktop", () => {
    const { container } = render(
      <FormFactorProvider value="desktop" scope="local">
        <AttachedView label="Desktop content" />
      </FormFactorProvider>,
    );
    expect(screen.getByTestId("desktop-view").textContent).toBe("Desktop content");
    expect(container.querySelector("[data-mobile-attached]")).toBeNull();
  });

  it("wraps with mobile touch chrome on touch form factor", () => {
    const { container } = render(
      <FormFactorProvider value="touch" platform="ios" scope="local">
        <AttachedView label="Mobile content" />
      </FormFactorProvider>,
    );
    expect(screen.getByTestId("desktop-view").textContent).toBe("Mobile content");
    expect(container.querySelector("[data-mobile-attached]")).not.toBeNull();
    expect(screen.getByText("Projects")).toBeTruthy();
  });
});
