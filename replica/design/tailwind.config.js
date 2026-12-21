/**
 * Tailwind mapping for the Qwark Rust rebuild design tokens.
 *
 * The shipped UI uses plain CSS with these same custom properties, so Tailwind is
 * not part of the production bundle. If a later surface adopts Tailwind, point
 * it at this config: every colour is `var(--color-*)`, never a hex literal.
 */
/** @type {import('tailwindcss').Config} */
module.exports = {
  content: ["./web/**/*.{html,js}", "./src/**/*.rs"],
  theme: {
    extend: {
      colors: {
        bg: "var(--color-bg)",
        surface: "var(--color-surface)",
        "surface-raised": "var(--color-surface-raised)",
        "surface-muted": "var(--color-surface-muted)",
        card: "var(--color-card)",
        "accent-soft": "var(--color-accent-soft)",
        text: "var(--color-text)",
        muted: "var(--color-text-muted)",
        accent: "var(--color-accent)",
        "accent-hover": "var(--color-accent-hover)",
        "on-accent": "var(--color-on-accent)",
        danger: "var(--color-danger)",
        "on-danger": "var(--color-on-danger)",
        "danger-bg": "var(--color-danger-bg)",
        success: "var(--color-success)",
        warning: "var(--color-warning)",
        "warning-bg": "var(--color-warning-bg)",
        border: "var(--color-border)",
        "border-strong": "var(--color-border-strong)",
        "border-input": "var(--color-border-input)",
        focus: "var(--color-focus)",
      },
      fontFamily: {
        sans: ["var(--font-sans)"],
        display: ["var(--font-display)"],
        mono: ["var(--font-mono)"],
      },
      fontSize: {
        xs: ["var(--text-xs)", { lineHeight: "var(--text-xs-line)", fontWeight: "var(--weight-xs)" }],
        sm: ["var(--text-sm)", { lineHeight: "var(--text-sm-line)", fontWeight: "var(--weight-sm)" }],
        base: ["var(--text-base)", { lineHeight: "var(--text-base-line)" }],
        md: ["var(--text-md)", { lineHeight: "var(--text-md-line)", fontWeight: "var(--weight-md)" }],
        lg: ["var(--text-lg)", { lineHeight: "var(--text-lg-line)", fontWeight: "var(--weight-lg)" }],
        xl: ["var(--text-xl)", { lineHeight: "var(--text-xl-line)", fontWeight: "var(--weight-xl)" }],
        display: ["var(--text-display)", { lineHeight: "var(--text-display-line)", fontWeight: "var(--weight-display)" }],
      },
      spacing: Object.fromEntries(
        [0, 2, 4, 6, 8, 10, 12, 14, 16, 20, 24, 28, 32, 40, 48, 56, 64, 80].map((n) => [n, `var(--space-${n})`])
      ),
      borderRadius: {
        xs: "var(--radius-xs)",
        sm: "var(--radius-sm)",
        md: "var(--radius-md)",
        lg: "var(--radius-lg)",
        xl: "var(--radius-xl)",
        pill: "var(--radius-pill)",
      },
      boxShadow: {
        card: "var(--shadow-card)",
        panel: "var(--shadow-panel)",
        window: "var(--shadow-window)",
        pop: "var(--shadow-pop)",
      },
      transitionTimingFunction: {
        tide: "var(--motion-ease)",
        spring: "var(--motion-spring)",
      },
      transitionDuration: {
        fast: "var(--motion-fast)",
        base: "var(--motion-base)",
        slow: "var(--motion-slow)",
      },
    },
  },
  plugins: [],
};
