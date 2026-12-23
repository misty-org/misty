import { cleanup, render } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { usePresentedPageHost } from "./presented_page_host";

function Host(props: { pageKey: string; presented: boolean }) {
  usePresentedPageHost(props.pageKey, props.presented);
  return null;
}

const marked = () => document.documentElement.hasAttribute("data-browser-page-presented");

afterEach(cleanup);

it("marks the window while any page is presented", () => {
  const first = render(<Host pageKey="web-page:a" presented={false} />);
  expect(marked()).toBe(false);
  first.rerender(<Host pageKey="web-page:a" presented />);
  const second = render(<Host pageKey="web-page:b" presented />);
  expect(marked()).toBe(true);
  first.unmount();
  expect(marked()).toBe(true);
  second.unmount();
  expect(marked()).toBe(false);
});
