import { describe, expect, it } from 'vitest';
import fixture from '../../../../test-vectors/queue-adoption.json';
import { adoptQueueState } from '../queueAdoption';
import type { PersistedQueue, RepeatMode, ServerQueue } from '../types';

interface LocalCase {
  tracks: string[];
  index: number;
  shuffle: boolean;
  repeat: string;
}

interface ServerCase {
  tracks: string[];
  index: number | null;
  position_ms: number;
}

interface ExpectedCase {
  source: 'server' | 'local';
  tracks: string[];
  index: number;
  shuffle: boolean;
  repeat: string;
  resume_seconds: number | null;
  resume_track_id: string | null;
}

interface Case {
  description: string;
  local: LocalCase | null;
  server: ServerCase | null;
  expected: ExpectedCase | null;
}

const catalog = fixture.tracks as Record<string, PersistedQueue['tracks'][number]>;

function resolve(ids: string[]) {
  return ids.map((id) => {
    const track = catalog[id];
    if (!track) throw new Error(`fixture names unknown track ${id}`);
    return track;
  });
}

describe('queue adoption conformance', () => {
  for (const testCase of fixture.cases as Case[]) {
    it(testCase.description, () => {
      const local: PersistedQueue | null = testCase.local
        ? {
            tracks: resolve(testCase.local.tracks),
            index: testCase.local.index,
            shuffle: testCase.local.shuffle,
            repeat: testCase.local.repeat as RepeatMode,
          }
        : null;
      const server: ServerQueue | null = testCase.server
        ? {
            tracks: resolve(testCase.server.tracks),
            index: testCase.server.index,
            position_ms: testCase.server.position_ms,
          }
        : null;

      const actual = adoptQueueState(local, server);
      if (testCase.expected === null) {
        expect(actual).toBeNull();
        return;
      }

      expect(actual).toEqual({
        source: testCase.expected.source,
        tracks: resolve(testCase.expected.tracks),
        index: testCase.expected.index,
        shuffle: testCase.expected.shuffle,
        repeat: testCase.expected.repeat,
        resume_seconds: testCase.expected.resume_seconds,
        resume_track_id: testCase.expected.resume_track_id,
      });
    });
  }
});
