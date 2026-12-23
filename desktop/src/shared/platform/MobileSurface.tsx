import type { ComponentType, ReactNode } from "react";
import {
  BackButton,
  FramedBar,
  OverflowFadeText,
  SafeArea,
  Text,
  useHideTabBar,
  useStack,
  useTouch,
} from "@misty/ui";

export interface MobileAttachmentOptions<P> {
  /**
   * Optional title for the injected mobile top bar when the desktop component
   * does not already draw its own touch back button.
   */
  title?: string | ((props: P) => string);
  /**
   * Set true when the wrapped desktop component already renders its own
   * `MobileBackSlot` or `ChannelHeader` / `LargeTitleHeader` with back support.
   */
  ownsMobileChrome?: boolean;
  /** Optional className applied to the touch wrapper container. */
  className?: string;
}

/**
 * Drop-in back button slot for existing desktop `FramedBar` headers:
 * renders nothing on desktop, and a native `BackButton` wired to `StackNavigator`
 * on touch whenever the user can go back.
 */
export function MobileBackSlot() {
  const touch = useTouch();
  const stack = useStack();
  if (!touch || !stack?.canGoBack) return null;
  return <BackButton onClick={stack.pop} />;
}

function MobileAttached<P extends object>({
  component: DesktopComponent,
  options,
  props,
}: {
  component: ComponentType<P>;
  options: MobileAttachmentOptions<P>;
  props: P;
}) {
  const touch = useTouch();
  const stack = useStack();
  useHideTabBar(touch);
  if (!touch) return <DesktopComponent {...props} />;
  const title = typeof options.title === "function" ? options.title(props) : options.title;
  const showChrome = !options.ownsMobileChrome && Boolean(title || stack?.canGoBack);
  const Frame = showChrome ? SafeArea : "div";
  return (
    <Frame
      data-mobile-attached=""
      className={`flex h-full min-h-0 w-full flex-col overflow-hidden ${options.className ?? ""}`}
    >
      {showChrome ? (
        <FramedBar
          start={
            <div className="flex min-w-0 items-center gap-1.5">
              {stack?.canGoBack ? <BackButton onClick={stack.pop} /> : null}
              {title ? (
                <Text size="control" weight="semibold" tone="bright" className="min-w-0">
                  <OverflowFadeText>{title}</OverflowFadeText>
                </Text>
              ) : null}
            </div>
          }
        />
      ) : null}
      <div className="min-h-0 flex-1 overflow-hidden pb-(--inset-bottom)">
        <DesktopComponent {...props} />
      </div>
    </Frame>
  );
}

/**
 * Internal React mobile decorator: wraps any existing desktop component so it
 * renders unchanged on desktop (`!useTouch()`) and adapts cleanly into a full-height
 * mobile `StackNavigator` screen on touch (`useTouch()`), optionally adding a
 * touch `FramedBar` with `BackButton` when the desktop component doesn't draw one.
 */
export function withMobileAttachment<P extends object>(
  DesktopComponent: ComponentType<P>,
  options: MobileAttachmentOptions<P> = {},
): ComponentType<P> {
  const attached = (props: P) => (
    <MobileAttached component={DesktopComponent} options={options} props={props} />
  );
  attached.displayName = `withMobileAttachment(${DesktopComponent.displayName ?? DesktopComponent.name ?? "Component"})`;
  return attached;
}

/**
 * Lightweight JSX helper equivalent of `withMobileAttachment` for wrapping
 * desktop sections or overlays inline on mobile.
 */
export function MobilePageWrapper({
  title,
  end,
  children,
}: {
  title: string;
  end?: ReactNode;
  children: ReactNode;
}) {
  const stack = useStack();
  return (
    <SafeArea
      data-mobile-attached=""
      className="flex h-full min-h-0 w-full flex-col overflow-hidden"
    >
      <FramedBar
        start={
          <div className="flex min-w-0 items-center gap-1.5">
            {stack?.canGoBack ? <BackButton onClick={stack.pop} /> : null}
            <Text size="control" weight="semibold" tone="bright" className="min-w-0">
              <OverflowFadeText>{title}</OverflowFadeText>
            </Text>
          </div>
        }
      >
        {end}
      </FramedBar>
      <div className="min-h-0 flex-1 overflow-y-auto">{children}</div>
    </SafeArea>
  );
}
