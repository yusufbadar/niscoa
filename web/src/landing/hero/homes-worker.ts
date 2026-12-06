/**
 * Builds picture homes off the main thread, so first paint and resizes never
 * wait for them, and pairs the homes of two pictures for a travel (see
 * match.ts). One message in, one message out per job. Results are
 * transferred, not copied.
 */
import { sampleHomes } from './homes';
import { matchHomes } from './match';
import { evaluatePicture, type PictureKind } from './pictures';

export interface HomesJob {
  job: 'homes';
  /** Which build this answers, so stale answers can be dropped. */
  ticket: number;
  index: number;
  kind: PictureKind;
  count: number;
  grid: number;
  seed: number;
}

export interface HomesResult {
  job: 'homes';
  ticket: number;
  index: number;
  data: Float32Array;
  area: number;
}

/** Pairs the homes of picture `from` (`a`) with those of picture `to` (`b`), `count` of each. */
export interface MatchJob {
  job: 'match';
  ticket: number;
  from: number;
  to: number;
  count: number;
  a: Float32Array;
  b: Float32Array;
}

export interface MatchResult {
  job: 'match';
  ticket: number;
  from: number;
  to: number;
  match: Uint32Array;
}

const scope = self as unknown as {
  onmessage: ((event: MessageEvent<HomesJob | MatchJob>) => void) | null;
  postMessage(message: HomesResult | MatchResult, transfer: Transferable[]): void;
};

scope.onmessage = (event) => {
  const message = event.data;
  if (message.job === 'match') {
    const { ticket, from, to, count, a, b } = message;
    const match = matchHomes(a, b, count);
    scope.postMessage({ job: 'match', ticket, from, to, match }, [match.buffer]);
    return;
  }
  const { ticket, index, kind, count, grid, seed } = message;
  const homes = sampleHomes(evaluatePicture(kind, grid), count, seed);
  scope.postMessage({ job: 'homes', ticket, index, data: homes.data, area: homes.area }, [homes.data.buffer]);
};
