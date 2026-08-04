/**
 * Toast notifications.
 *
 * Measured from the reference app: light pill with dark text.
 * Pixel census of the reference shows 88% of toast pixels above luminance 200 — the
 * light appearance is not a visual illusion from the check disc, it's the container.
 * A "black pill" is the natural assumption from a glance but contradicts the measurement.
 */

import { useUiStore } from '../store/ui';

function CheckIcon() {
  return (
    <svg width="12" height="12" viewBox="0 0 12 12" fill="none">
      <path
        d="M2 6L4.5 8.5L10 2"
        stroke="white"
        strokeWidth="3"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function ErrorIcon() {
  return (
    <svg width="12" height="12" viewBox="0 0 12 12" fill="none">
      <path
        d="M2 10L10 2M10 10L2 2"
        stroke="white"
        strokeWidth="3"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function Toaster(): JSX.Element | null {
  const toasts = useUiStore((s) => s.toasts);
  const dismissToast = useUiStore((s) => s.dismissToast);

  if (toasts.length === 0) return null;

  return (
    <div className="pointer-events-none absolute bottom-[83px] left-1/2 -translate-x-1/2 z-50 flex flex-col gap-1.5">
      {toasts.map((toast) => (
        <button
          key={toast.id}
          type="button"
          onClick={() => dismissToast(toast.id)}
          className={`pointer-events-auto flex items-center gap-2 h-[31px] rounded-toast px-3 font-semibold text-meta ${
            toast.kind === 'error'
              ? 'bg-toast text-danger'
              : 'bg-toast text-toast-fg'
          }`}
        >
          <div
            className={`h-3 w-3 rounded-full flex items-center justify-center flex-shrink-0 ${
              toast.kind === 'error' ? 'bg-danger' : 'bg-toast-fg'
            }`}
          >
            {toast.kind === 'error' ? <ErrorIcon /> : <CheckIcon />}
          </div>
          <span>{toast.message}</span>
        </button>
      ))}
    </div>
  );
}
