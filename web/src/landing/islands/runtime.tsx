/**
 * The React half of the island loader. islands.ts imports this module with
 * import() only when an island starts, so React never reaches the landing
 * page's first load.
 */
import { Component, createElement, useEffect, type ComponentType, type ReactNode } from 'react';
import { createRoot } from 'react-dom/client';

/** Props the loader adds to a managed island (see shape-waves.tsx). */
export interface IslandSignals {
  /** Call once the component has drawn its first frame. */
  onIslandReady: () => void;
  /** Call when the component cannot run. The loader shows the static fallback. */
  onIslandFail: (error: unknown) => void;
}

// The loader only knows a component by name, so its props are untyped here.
// islands.ts types them per island (IslandProps).
export type IslandComponent = ComponentType<any>;

export interface RenderCallbacks {
  /** True when the component calls onIslandReady and onIslandFail itself. */
  managed: boolean;
  onReady: () => void;
  onFail: (error: unknown) => void;
}

interface BoundaryProps {
  onFail: (error: unknown) => void;
  children?: ReactNode;
}

/** Catches render and effect errors so a broken canvas never breaks the page. */
class Boundary extends Component<BoundaryProps, { failed: boolean }> {
  override state = { failed: false };

  static getDerivedStateFromError(): { failed: boolean } {
    return { failed: true };
  }

  override componentDidCatch(error: unknown): void {
    this.props.onFail(error);
  }

  override render(): ReactNode {
    return this.state.failed ? null : this.props.children;
  }
}

/** Reports ready one frame after the first commit, when the canvas has drawn. */
function ReadyAfterCommit({ onReady, children }: { onReady: () => void; children?: ReactNode }): ReactNode {
  useEffect(() => {
    const frame = requestAnimationFrame(onReady);
    return () => cancelAnimationFrame(frame);
  }, [onReady]);
  return children;
}

/** Renders `component` into `container`. Returns the unmount function. */
export function render(
  container: HTMLElement,
  component: IslandComponent,
  props: Record<string, unknown>,
  callbacks: RenderCallbacks,
): () => void {
  const root = createRoot(container, {
    onUncaughtError: (error) => callbacks.onFail(error),
    onRecoverableError: () => {},
  });
  const element = callbacks.managed
    ? createElement(component, { ...props, onIslandReady: callbacks.onReady, onIslandFail: callbacks.onFail })
    : createElement(ReadyAfterCommit, { onReady: callbacks.onReady }, createElement(component, props));
  root.render(createElement(Boundary, { onFail: callbacks.onFail }, element));
  let mounted = true;
  return () => {
    if (!mounted) return;
    mounted = false;
    // Unmounting during a React commit warns, so it waits for the next task.
    setTimeout(() => root.unmount(), 0);
  };
}
