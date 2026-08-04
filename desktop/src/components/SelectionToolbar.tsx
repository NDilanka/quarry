import { useState } from 'react';
import { openDeeplink } from '../api/bindings';
import { useNotesStore } from '../store/notes';
import { useUiStore } from '../store/ui';

export function SelectionToolbar(): JSX.Element | null {
  const count = useNotesStore((s) => s.selected.size);
  const [busy, setBusy] = useState(false);

  if (count === 0) return null;

  const runAction = async (fn: () => Promise<void>) => {
    setBusy(true);
    try {
      await fn();
    } catch (e) {
      useUiStore.getState().toast(String(e), 'error');
    } finally {
      setBusy(false);
    }
  };

  const handleCopy = () =>
    runAction(async () => {
      const result = await useNotesStore.getState().copySelectedAsList();
      await navigator.clipboard.writeText(result);
      useUiStore.getState().toast(`Copied ${count} items`);
    });

  const handleMerge = () => runAction(() => useNotesStore.getState().mergeSelected());

  const handleSendTo = (tool: 'claude' | 'cursor') =>
    runAction(async () => {
      const text = await useNotesStore.getState().copySelectedAsList();
      if (!text.trim()) return;
      const url =
        tool === 'claude'
          ? `claude://claude.ai/new?q=${encodeURIComponent(text.slice(0, 14000))}`
          : `cursor://anysphere.cursor-deeplink/prompt?text=${encodeURIComponent(text)}`;
      await openDeeplink(url);
    });

  return (
    <div className="flex items-center gap-3 border-t border-border bg-surface px-3 py-2">
      <span className="text-muted text-xs tabular-nums">{count} selected</span>
      <div className="ml-auto flex flex-wrap items-center gap-3">
        <button
          type="button"
          onClick={() => handleSendTo('claude')}
          disabled={busy}
          className="text-xs font-medium text-accent disabled:opacity-50"
        >
          → Claude
        </button>
        <button
          type="button"
          onClick={() => handleSendTo('cursor')}
          disabled={busy}
          className="text-xs font-medium text-accent disabled:opacity-50"
        >
          → Cursor
        </button>
        <button
          type="button"
          onClick={handleCopy}
          disabled={busy}
          className="text-xs font-medium text-accent disabled:opacity-50"
        >
          Copy as list
        </button>
        <button
          type="button"
          onClick={handleMerge}
          disabled={count < 2 || busy}
          className="text-xs font-medium text-accent disabled:opacity-50"
        >
          Merge
        </button>
        <button
          type="button"
          onClick={() => useNotesStore.getState().clearSelected()}
          disabled={busy}
          className="text-xs font-medium text-muted hover:text-text disabled:opacity-50"
        >
          Clear
        </button>
      </div>
    </div>
  );
}
