/**
 * Without this file Vite never runs Tailwind: the @tailwind directives are
 * dropped and every utility class in the app silently does nothing. The build
 * still succeeds and tsc still passes, so the only symptom is unstyled HTML —
 * which is exactly how it was found (a screenshot), not by any gate.
 */
export default {
  plugins: {
    tailwindcss: {},
    autoprefixer: {},
  },
};
