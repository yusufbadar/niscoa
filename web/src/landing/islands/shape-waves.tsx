/**
 * ShapeWaves as an island. ShapeWaves needs WebGPU. This wrapper tells the
 * loader when the first frame is on screen (the component sets
 * data-ready="true" on its root) and hands any onError to the loader, which
 * then removes the canvas and leaves the static wordmark in the placeholder.
 *
 * The intro plays where it can be seen. The loader mounts the island a screen
 * ahead, and ShapeWaves would play its intro at mount, off screen. So with
 * `intro` on, the wrapper keeps the canvas hidden and the intro off until a
 * third of the box is in view, then turns the intro on. The intro plays once
 * per page load: after that the canvas stays shown and the observer stops.
 * Hidden, the canvas shows the root's background colour, which is also the
 * intro's first frame, so the canvas shows at once, without ShapeWaves' own
 * fade, and nothing jumps. With reduced motion the component skips the intro and draws
 * its still, finished field, and the wrapper never hides it.
 *
 * ShapeWaves itself draws its text as holes in the field of shapes. With
 * `letters: 'fill'` the wrapper turns that round: ShapeWaves draws the field
 * with no text, and a layer above it holds the text in white on a plain
 * ground, blended with "darken". Inside the glyphs the shapes show, everywhere
 * else the ground does. The vendored component stays as it is. The layer's
 * ground, font size and face come from the page's CSS (.shape-waves-letters).
 */
import { useEffect, useRef, useState, type ReactNode } from 'react';
import ShapeWaves, { type ShapeWavesProps } from '../../vendor/react-bits/ShapeWaves/ShapeWaves';
import type { IslandSignals } from './runtime';

export interface ShapeWavesLetters {
  /** 'holes' (the component's own way, the default) or 'fill'. */
  letters?: 'holes' | 'fill';
  /**
   * cellSize below 48rem, where the box is short and the letters small, so
   * their strokes stay several cells wide. Default: cellSize at every width.
   */
  smallCellSize?: number;
}

const SMALL = '(max-width: 47.99rem)';

export type ShapeWavesIslandProps = ShapeWavesProps & ShapeWavesLetters & IslandSignals;

/** Share of the box that must be in view before the intro starts. */
const INTRO_IN_VIEW = 0.34;

function prefersReducedMotion(): boolean {
  return typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

export default function ShapeWavesIsland({
  onIslandReady,
  onIslandFail,
  onError,
  letters = 'holes',
  text = '',
  intro = true,
  className = '',
  cellSize,
  smallCellSize,
  ...props
}: ShapeWavesIslandProps): ReactNode {
  const holder = useRef<HTMLDivElement>(null);
  const [small, setSmall] = useState(() => smallCellSize !== undefined && window.matchMedia(SMALL).matches);
  const fill = letters === 'fill' && text.trim() !== '';
  const gated = intro && !prefersReducedMotion();
  // Whether the intro has been turned on (the first time the box is in view).
  const [started, setStarted] = useState(!gated);
  // The canvas is hidden while it waits for an intro.
  const [waiting, setWaiting] = useState(gated);

  useEffect(() => {
    const target = holder.current?.firstElementChild;
    if (!target) return undefined;
    const check = (): boolean => {
      if (target.getAttribute('data-ready') !== 'true') return false;
      onIslandReady();
      return true;
    };
    if (check()) return undefined;
    const observer = new MutationObserver(() => {
      if (check()) observer.disconnect();
    });
    observer.observe(target, { attributes: true, attributeFilter: ['data-ready'] });
    return () => observer.disconnect();
  }, [onIslandReady]);

  useEffect(() => {
    if (smallCellSize === undefined) return undefined;
    const query = window.matchMedia(SMALL);
    const update = (): void => setSmall(query.matches);
    update();
    query.addEventListener('change', update);
    return () => query.removeEventListener('change', update);
  }, [smallCellSize]);

  useEffect(() => {
    const target = holder.current?.firstElementChild;
    if (!gated || !target || typeof IntersectionObserver !== 'function') {
      setStarted(true);
      setWaiting(false);
      return undefined;
    }
    let frame = 0;
    const show = (): void => {
      // Two frames: the component draws the intro's first frame before the canvas shows.
      frame = requestAnimationFrame(() => {
        frame = requestAnimationFrame(() => {
          frame = 0;
          setWaiting(false);
        });
      });
    };
    const observer = new IntersectionObserver(
      (entries) => {
        const entry = entries[entries.length - 1];
        if (!entry || !entry.isIntersecting || entry.intersectionRatio < INTRO_IN_VIEW) return;
        // Once per page load: stop watching as soon as the intro starts.
        observer.disconnect();
        if (prefersReducedMotion()) {
          setWaiting(false);
          return;
        }
        setStarted(true);
        show();
      },
      { threshold: [0, INTRO_IN_VIEW] },
    );
    observer.observe(target);
    return () => {
      observer.disconnect();
      if (frame) cancelAnimationFrame(frame);
    };
  }, [gated]);

  return (
    <div ref={holder} style={{ display: 'contents' }}>
      <ShapeWaves
        {...props}
        text={fill ? '' : text}
        cellSize={small ? smallCellSize : cellSize}
        intro={intro && started}
        className={[className, gated ? 'shape-waves--gated' : '', waiting ? 'shape-waves--waiting' : ''].filter(Boolean).join(' ')}
        onError={(error) => {
          onError?.(error);
          onIslandFail(error);
        }}
      />
      {fill ? (
        <div className="shape-waves-letters" aria-hidden="true">
          {text}
        </div>
      ) : null}
    </div>
  );
}
