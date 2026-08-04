/**
 * F15 — reminders.
 *
 * `Frontmatter.remind` is an RFC3339 UTC timestamp. When it passes, fire one
 * OS notification. Deliberately dumb: a reminder the user set themselves fires
 * when they said it should, and nothing else surprises them.
 *
 * `SearchHit` deliberately does not carry `remind`, so we fetch full records
 * ourselves. A note's record is fetched at most once per session unless its
 * `updated` timestamp changes; each due note notifies exactly once per session.
 * Notification permission is requested lazily, only when a reminder is first
 * due — never on mount.
 */
import { useEffect, useRef } from 'react';
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from '@tauri-apps/plugin-notification';
import { getNote, searchNotes } from '../api/bindings';

const TICK_MS = 60_000;
/** Mirrors the store's default query so we cover every note. */
const ALL_NOTES = { tags: [], limit: 500, sort: 'updated_desc' as const };

export function useReminders(): void {
  /** Note id -> `remind` value. Populated from a full `getNote` fetch. */
  const remindCache = useRef<Map<string, string | null>>(new Map());
  /** Note id -> `updated` at the time we fetched its record. */
  const fetchedUpdated = useRef<Map<string, string>>(new Map());
  /** Note ids already notified this session — never re-notify. */
  const fired = useRef<Set<string>>(new Set());
  /** Whether we have already asked the OS for permission this session. */
  const askedPermission = useRef(false);

  useEffect(() => {
    let dead = false;

    const ensurePermission = async (): Promise<boolean> => {
      try {
        if (await isPermissionGranted()) return true;
        if (askedPermission.current) return false;
        askedPermission.current = true;
        return (await requestPermission()) === 'granted';
      } catch {
        return false;
      }
    };

    const check = async (): Promise<void> => {
      try {
        const hits = await searchNotes(ALL_NOTES);
        for (const hit of hits) {
          try {
            if (fetchedUpdated.current.get(hit.id) !== hit.updated) {
              const note = await getNote(hit.id);
              remindCache.current.set(hit.id, note.frontmatter.remind ?? null);
              fetchedUpdated.current.set(hit.id, hit.updated);
            }
            const remind = remindCache.current.get(hit.id);
            if (remind == null) continue;
            if (new Date(remind).getTime() > Date.now()) continue;
            if (fired.current.has(hit.id)) continue;

            fired.current.add(hit.id);
            const ok = await ensurePermission();
            if (ok && !dead) {
              sendNotification({ title: 'Quarry', body: hit.snippet.slice(0, 80) });
            }
          } catch {
            // A single bad note must not kill the whole tick.
          }
        }
      } catch {
        // A failing check is silent: never toast on a loop, never crash.
      }
    };

    void check();
    const timer = setInterval(() => void check(), TICK_MS);
    return () => {
      dead = true;
      clearInterval(timer);
    };
  }, []);
}
