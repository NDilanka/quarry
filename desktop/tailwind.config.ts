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
        panel: 'rgb(var(--q-panel-rgb) / <alpha-value>)',
        card: 'rgb(var(--q-card-rgb) / <alpha-value>)',
        'card-hover': 'rgb(var(--q-card-hover-rgb) / <alpha-value>)',
        field: 'rgb(var(--q-field-rgb) / <alpha-value>)',
        text: 'rgb(var(--q-text-rgb) / <alpha-value>)',
        secondary: 'rgb(var(--q-text-2-rgb) / <alpha-value>)',
        placeholder: 'rgb(var(--q-placeholder-rgb) / <alpha-value>)',
        rule: 'rgb(var(--q-rule-rgb) / <alpha-value>)',
        'field-border': 'rgb(var(--q-field-border-rgb) / <alpha-value>)',
        check: 'rgb(var(--q-check-rgb) / <alpha-value>)',
        accent: 'rgb(var(--q-accent-rgb) / <alpha-value>)',
        toast: 'rgb(var(--q-toast-bg-rgb) / <alpha-value>)',
        'toast-fg': 'rgb(var(--q-toast-fg-rgb) / <alpha-value>)',
        keycap: 'rgb(var(--q-keycap-rgb) / <alpha-value>)',
        danger: 'rgb(var(--q-danger-rgb) / <alpha-value>)',
      },
      borderRadius: {
        panel: '32px',
        card: '15px',
        composer: '16px',
        menu: '13px',
        toast: '13px',
        keycap: '7px',
      },
      boxShadow: {
        panel: '0 10px 30px rgb(0 0 0 / 0.28), 0 2px 6px rgb(0 0 0 / 0.14)',
        menu: '0 4px 12px rgb(0 0 0 / 0.18), 0 0 1px rgb(0 0 0 / 0.25)',
      },
      fontSize: {
        keycap: ['11px', '16px'],
        section: ['10px', '16px'],
        meta: ['12px', '16px'],
        body: ['13px', '18px'],
        title: ['14px', '18px'],
      },
      letterSpacing: { section: '0.08em', tight: '-0.006em' },
      fontFamily: {
        sans: ['var(--q-font-sans)'],
        mono: ['var(--q-font-mono)'],
      },
    },
  },
  plugins: [],
} satisfies Config;
