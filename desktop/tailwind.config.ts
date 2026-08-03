import type { Config } from 'tailwindcss';

/**
 * CONTRACTS.md section 7: themes are CSS custom properties switched by a
 * `data-theme` attribute on :root. Components reference these semantic names —
 * never a raw hex value, and never a `dark:` variant scattered through markup.
 */
export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  darkMode: ['class', '[data-theme="dark"]'],
  theme: {
    extend: {
      colors: {
        bg: 'var(--q-bg)',
        surface: 'var(--q-surface)',
        'surface-hover': 'var(--q-surface-hover)',
        border: 'var(--q-border)',
        text: 'var(--q-text)',
        muted: 'var(--q-text-muted)',
        accent: 'var(--q-accent)',
        danger: 'var(--q-danger)',
      },
      fontFamily: {
        sans: ['var(--q-font-sans)'],
        mono: ['var(--q-font-mono)'],
      },
    },
  },
  plugins: [],
} satisfies Config;
