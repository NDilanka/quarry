/**
 * Settings panel.
 *
 * CONTRACT: reads Capabilities and HIDES or annotates any control this OS or
 * session cannot honor. Never render a setting that silently does nothing.
 */
import { useEffect, useState } from 'react';
import {
  checkForUpdate,
  getAppVersion,
  installUpdate,
  onUpdateAvailable,
  reregisterHotkeys,
  type UpdateCheck,
} from '../api/bindings';
import { useSettingsStore } from '../store/settings';
import { useUiStore } from '../store/ui';
import type { Hotkey, Keybindings, PanelMode, Theme } from '../api/types';

const THEMES: { label: string; value: Theme }[] = [
  { label: 'System', value: 'system' },
  { label: 'Light', value: 'light' },
  { label: 'Dark', value: 'dark' },
];

const PANEL_MODES: { label: string; value: PanelMode }[] = [
  { label: 'Normal', value: 'normal' },
  { label: 'Pinned HUD', value: 'pinned_hud' },
];

const DONE_DISPLAYS: { label: string; value: 'dim' | 'hide' | 'archive' }[] = [
  { label: 'Dim', value: 'dim' },
  { label: 'Hide', value: 'hide' },
  { label: 'Archive', value: 'archive' },
];

const SHORTCUTS: { field: keyof Keybindings; label: string }[] = [
  { field: 'capture_selection', label: 'Capture selection' },
  { field: 'quick_capture', label: 'Quick capture' },
  { field: 'toggle_panel', label: 'Show / hide panel' },
  { field: 'toggle_pinned_hud', label: 'Toggle pinned HUD' },
];

const MODIFIER_LABELS: { flag: 'ctrl' | 'shift' | 'alt' | 'meta'; label: string }[] = [
  { flag: 'ctrl', label: 'Ctrl' },
  { flag: 'shift', label: 'Shift' },
  { flag: 'alt', label: 'Alt' },
  { flag: 'meta', label: 'Super' },
];

/** The `Key`/`Digit` prefixes are layout-independent noise; strip them for reading. */
const prettyKey = (code: string) => code.replace(/^Key/, '').replace(/^Digit/, '');

const prettyHotkey = (hotkey: Hotkey) => {
  const parts = MODIFIER_LABELS.filter((m) => hotkey[m.flag]).map((m) => m.label);
  return [...parts, prettyKey(hotkey.code)].join('+');
};

export function SettingsPanel(): JSX.Element | null {
  const open = useUiStore((s) => s.settingsOpen);
  const closeSettings = useUiStore((s) => s.closeSettings);
  const settings = useSettingsStore((s) => s.settings);
  const capabilities = useSettingsStore((s) => s.capabilities);
  const patch = useSettingsStore((s) => s.patch);

  const [recording, setRecording] = useState<keyof Keybindings | null>(null);
  const [hints, setHints] = useState<Partial<Record<keyof Keybindings, string>>>({});
  const [checking, setChecking] = useState(false);
  const [update, setUpdate] = useState<UpdateCheck | null>(null);
  // "What version am I on" is the first question in every bug report, so this is
  // shown at the top unconditionally rather than buried below the fold.
  const [version, setVersion] = useState<string | null>(null);
  /** Set by the background startup check, independent of the Check now button. */
  const [announced, setAnnounced] = useState<string | null>(null);

  const runCheck = async () => {
    setChecking(true);
    try {
      // checkForUpdate never throws: a failed check comes back as `error`.
      setUpdate(await checkForUpdate());
    } finally {
      setChecking(false);
    }
  };

  // The app has to exit for the installer to replace its own files on Windows.
  // A window that vanishes with no warning reads as a crash, so ask first.
  const runInstall = async () => {
    if (!window.confirm('Quarry will close, update, and reopen. Continue?')) return;
    try {
      await installUpdate();
    } catch (err) {
      useUiStore.getState().toast(String(err), 'error');
    }
  };

  const saveBinding = async (field: keyof Keybindings, hotkey: Hotkey) => {
    const current = useSettingsStore.getState().settings;
    if (!current) return;
    const next = {
      ...current,
      keybindings: { ...current.keybindings, [field]: hotkey },
    };
    await useSettingsStore.getState().save(next);
    const failed = await reregisterHotkeys();
    if (failed.length > 0) {
      const names = failed.join(', ');
      const message = `${names} is already in use by another app`;
      useUiStore.getState().toast(message, 'error');
      setHints((h) => ({ ...h, [field]: message }));
      return;
    }
    useUiStore.getState().toast('Shortcut updated');
  };

  // A local call that cannot meaningfully fail, but a rejected promise here
  // would blank the whole panel, so fall back to a label instead of nothing.
  useEffect(() => {
    let alive = true;
    getAppVersion()
      .then((v) => {
        if (alive) setVersion(v);
      })
      .catch(() => {
        if (alive) setVersion(null);
      });
    return () => {
      alive = false;
    };
  }, []);

  // `listen` resolves after a round-trip, so the component can unmount before we
  // hold the unlisten fn — track that and tear down as soon as it arrives.
  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    void onUpdateAvailable((v) => setAnnounced(v)).then((fn) => {
      if (alive) unlisten = fn;
      else fn();
    });
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        closeSettings();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [open, closeSettings]);

  useEffect(() => {
    if (!recording) return;
    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Escape') {
        setRecording(null);
        return;
      }
      const code = e.code;
      if (
        code.startsWith('Shift') ||
        code.startsWith('Control') ||
        code.startsWith('Alt') ||
        code.startsWith('Meta')
      ) {
        return;
      }
      const hotkey: Hotkey = { code, ctrl: e.ctrlKey, shift: e.shiftKey, alt: e.altKey, meta: e.metaKey };
      if (!hotkey.ctrl && !hotkey.shift && !hotkey.alt && !hotkey.meta) {
        setHints((h) => ({ ...h, [recording]: 'Include Ctrl, Alt or Shift.' }));
        return;
      }
      setHints((h) => ({ ...h, [recording]: undefined }));
      setRecording(null);
      void saveBinding(recording, hotkey);
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [recording]);

  if (!open || !settings || !capabilities) return null;

  const noteFor = (keywords: string[]): string | undefined =>
    capabilities.notes.find((n) => keywords.some((k) => n.toLowerCase().includes(k)));

  const hudBlocked = !capabilities.non_activating_panel;
  const taskbarBlocked = !capabilities.hide_from_taskbar;

  const segButton = (
    active: boolean,
    disabled: boolean,
    label: string,
    onClick: () => void,
  ) => (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className={`rounded-card px-3 py-1 text-body transition-colors disabled:cursor-not-allowed disabled:opacity-50 ${
        active ? 'bg-card-hover text-text' : 'text-secondary hover:bg-card-hover'
      }`}
    >
      {label}
    </button>
  );

  return (
    <div className="bg-panel absolute inset-0 z-40 overflow-y-auto">
      <div className="border-rule mx-auto w-full max-w-xl border-x px-4">
        <div className="border-rule flex items-start justify-between border-b py-3">
          <div className="min-w-0">
            <h1 className="text-text text-title font-semibold">Settings</h1>
            <p className="text-secondary text-meta">Quarry {version ?? '(version unknown)'}</p>
          </div>
          <button
            type="button"
            onClick={closeSettings}
            className="bg-card-hover text-text shrink-0 rounded-card px-2 py-1 text-body"
          >
            Close
          </button>
        </div>

        {announced && (
          // A waiting update is good news, not a fault — accent border, never danger.
          <div className="border-accent bg-card text-text mt-3 flex items-center justify-between gap-2 rounded-card border px-3 py-2 text-body">
            <span className="min-w-0">Quarry {announced} is available</span>
            <button
              type="button"
              onClick={() => void runInstall()}
              className="bg-card-hover text-text shrink-0 rounded-card px-3 py-1 text-body"
            >
              Install and restart
            </button>
          </div>
        )}

        {capabilities.global_hotkey === false && (
          <div className="border-danger text-danger mt-3 rounded-card border px-3 py-2 text-body">
            <p className="font-medium">Global shortcuts are unavailable in this session.</p>
            {capabilities.notes.map((note) => (
              <p key={note} className="mt-1">
                {note}
              </p>
            ))}
          </div>
        )}

        <section className="py-4">
          <h2 className="text-secondary text-meta font-semibold uppercase tracking-wide">Appearance</h2>
          <div className="mt-2">
            <div className="flex items-center gap-2">
              <span className="text-text w-20 text-body">Theme</span>
              {THEMES.map((t) =>
                segButton(settings.theme === t.value, false, t.label, () => {
                  void patch('theme', t.value);
                }),
              )}
            </div>
          </div>
          <div className="mt-4">
            <div className="flex items-center gap-3">
              <span className="text-text w-20 text-body">Panel opacity</span>
              <input
                type="range"
                min={0.3}
                max={1}
                step={0.05}
                value={settings.panel_opacity}
                onChange={(e) => void patch('panel_opacity', Number(e.target.value))}
                className="accent-accent flex-1"
              />
              <span className="text-secondary w-12 text-right text-body">
                {Math.round(settings.panel_opacity * 100)}%
              </span>
            </div>
          </div>
        </section>

        <section className="border-rule border-t py-4">
          <h2 className="text-secondary text-meta font-semibold uppercase tracking-wide">Window</h2>
          <div className="mt-2">
            <div className="flex items-center gap-2">
              <span className="text-text w-20 text-body">Panel mode</span>
              {PANEL_MODES.map((m) =>
                segButton(settings.panel_mode === m.value, hudBlocked && m.value === 'pinned_hud', m.label, () => {
                  void patch('panel_mode', m.value);
                }),
              )}
            </div>
            {hudBlocked && (
              <p className="text-secondary mt-1 pl-[88px] text-meta">
                {noteFor(['hud', 'activat', 'always']) ?? 'Not supported on this system.'}
              </p>
            )}
          </div>
          <label className="mt-4 flex items-center gap-2">
            <input
              type="checkbox"
              checked={settings.hide_from_taskbar}
              disabled={taskbarBlocked}
              onChange={(e) => void patch('hide_from_taskbar', e.target.checked)}
              className="accent-accent disabled:opacity-50"
            />
            <span className="text-text text-body">Hide from taskbar and Alt-Tab</span>
          </label>
          {taskbarBlocked && (
            <p className="text-secondary mt-1 pl-6 text-meta">
              {noteFor(['taskbar', 'alt-tab', 'alt tab']) ?? 'Not supported on this system.'}
            </p>
          )}
          <label className="mt-2 flex items-center gap-2">
            <input
              type="checkbox"
              checked={settings.start_at_login}
              onChange={(e) => void patch('start_at_login', e.target.checked)}
              className="accent-accent"
            />
            <span className="text-text text-body">Start at login</span>
          </label>
        </section>

        <section className="border-rule border-t py-4">
          <h2 className="text-secondary text-meta font-semibold uppercase tracking-wide">Capture</h2>
          <label className="mt-2 flex items-center gap-2">
            <input
              type="checkbox"
              checked={settings.double_shift_capture}
              onChange={(e) => void patch('double_shift_capture', e.target.checked)}
              className="accent-accent"
            />
            <span className="text-text text-body">Double-tap Shift to capture</span>
          </label>
          <p className="text-secondary mt-1 pl-6 text-meta">
            Uses a low-level keyboard hook. Off by default.
          </p>
          <div className="mt-4 flex items-center gap-2">
            <span className="text-text w-20 text-body">Done items</span>
            {DONE_DISPLAYS.map((d) =>
              segButton(settings.done_display === d.value, false, d.label, () => {
                void patch('done_display', d.value);
              }),
            )}
          </div>
        </section>

        <section className="border-rule border-t py-4">
          <h2 className="text-secondary text-meta font-semibold uppercase tracking-wide">Shortcuts</h2>
          <div className="mt-2">
            {SHORTCUTS.map(({ field, label }) => {
              const hotkey = settings.keybindings[field];
              const isRecording = recording === field;
              const hint = hints[field];
              return (
                <div key={field} className="mt-2 flex items-center justify-between gap-2">
                  <div className="min-w-0">
                    <span className="text-text text-body">{label}</span>
                    <div className="mt-1">
                      <span
                        className="bg-card-hover text-text rounded-card px-2 py-0.5 text-meta"
                        title={hotkey.code}
                      >
                        {prettyHotkey(hotkey)}
                      </span>
                    </div>
                    {hint && <p className="text-danger mt-1 text-meta">{hint}</p>}
                  </div>
                  <button
                    type="button"
                    onClick={() => {
                      setHints((h) => ({ ...h, [field]: undefined }));
                      setRecording(isRecording ? null : field);
                    }}
                    className="bg-card-hover text-text shrink-0 rounded-card px-3 py-1 text-body"
                  >
                    {isRecording ? 'Press keys…' : 'Change'}
                  </button>
                </div>
              );
            })}
          </div>
        </section>

        <section className="border-rule border-t py-4">
          <h2 className="text-secondary text-meta font-semibold uppercase tracking-wide">Updates</h2>
          <label className="mt-2 flex items-center gap-2">
            <input
              type="checkbox"
              checked={settings.check_for_updates}
              onChange={(e) => void patch('check_for_updates', e.target.checked)}
              className="accent-accent"
            />
            <span className="text-text text-body">Check for updates</span>
          </label>

          <div className="mt-3 flex items-center gap-2">
            <button
              type="button"
              onClick={() => void runCheck()}
              disabled={checking}
              className="bg-card-hover text-text rounded-card px-3 py-1 text-body disabled:cursor-not-allowed disabled:opacity-50"
            >
              {checking ? 'Checking…' : 'Check now'}
            </button>
            {update?.available && (
              <button
                type="button"
                onClick={() => void runInstall()}
                className="bg-card-hover text-accent rounded-card px-3 py-1 text-body"
              >
                Install and restart
              </button>
            )}
          </div>
          {update && (
            // Being offline is ordinary, not something the user must act on, so
            // a failed check is muted text and never the danger colour.
            <p className="text-secondary mt-2 text-meta">
              {update.error !== null
                ? "Couldn't reach the update server."
                : update.available
                  ? `Version ${update.version} is available`
                  : `You're on the latest version (${update.current}).`}
            </p>
          )}
        </section>

        <div className="border-rule border-t py-3">
          <p className="text-secondary text-body">Vault: {settings.vault_path ?? 'No vault chosen'}</p>
        </div>
      </div>
    </div>
  );
}
