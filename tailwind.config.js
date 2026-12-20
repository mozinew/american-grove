/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        forest: { DEFAULT: "rgb(var(--forest-rgb) / <alpha-value>)", deep: "rgb(var(--forestdeep-rgb) / <alpha-value>)", soft: "rgb(var(--forestsoft-rgb) / <alpha-value>)" },
        coral: { DEFAULT: "rgb(var(--coral-rgb) / <alpha-value>)", soft: "rgb(var(--coralsoft-rgb) / <alpha-value>)" },
        canvas: "rgb(var(--bg-rgb) / <alpha-value>)",
        bg: "rgb(var(--bg-rgb) / <alpha-value>)",
        panel: { DEFAULT: "rgb(var(--panel-rgb) / <alpha-value>)", 2: "rgb(var(--panel2-rgb) / <alpha-value>)" },
        line: { DEFAULT: "rgb(var(--line-rgb) / <alpha-value>)", strong: "rgb(var(--linestrong-rgb) / <alpha-value>)" },
        ink: "rgb(var(--ink-rgb) / <alpha-value>)",
        muted: "rgb(var(--muted-rgb) / <alpha-value>)",
      },
      fontFamily: {
        sans: ["-apple-system", "BlinkMacSystemFont", "PingFang SC", "Helvetica Neue", "sans-serif"],
        display: ["Iowan Old Style", "Palatino Linotype", "Songti SC", "Georgia", "serif"],
        mono: ["SFMono-Regular", "ui-monospace", "Menlo", "monospace"],
      },
      boxShadow: {
        soft: "0 18px 50px -24px rgba(23, 61, 42, .25)",
        card: "0 1px 2px rgba(23,52,40,.04), 0 12px 34px -25px rgba(23,52,40,.28)",
      },
      keyframes: {
        "fade-up": { "0%": { opacity: "0", transform: "translateY(8px)" }, "100%": { opacity: "1", transform: "translateY(0)" } },
        sway: { "0%,100%": { transform: "rotate(-1.2deg)" }, "50%": { transform: "rotate(1.2deg)" } },
        float: { "0%,100%": { transform: "translateY(0)" }, "50%": { transform: "translateY(-5px)" } },
      },
      animation: {
        "fade-up": "fade-up .38s cubic-bezier(.22,.8,.3,1) both",
        sway: "sway 5s ease-in-out infinite",
        float: "float 4.5s ease-in-out infinite",
      },
    },
  },
  plugins: [],
};
