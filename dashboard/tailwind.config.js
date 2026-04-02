export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    extend: {
      fontFamily: { sans: ['"Inter"', 'sans-serif'], mono: ['"JetBrains Mono"', 'monospace'] },
      colors: {
        surface: { DEFAULT: '#0d1117', raised: '#161b22', border: '#21262d' },
        brand:   { DEFAULT: '#2563eb', dim: '#1d4ed8' },
        danger:  '#ef4444', warning: '#f59e0b', success: '#22c55e',
        muted:   '#8b949e',
      },
      keyframes: {
        'slide-in': { from: { opacity:'0', transform:'translateY(4px)' }, to: { opacity:'1', transform:'translateY(0)' } },
        'pulse-dot': { '0%,100%': { opacity:'1' }, '50%': { opacity:'0.3' } },
      },
      animation: { 'slide-in':'slide-in 0.15s ease-out', 'pulse-dot':'pulse-dot 1.4s ease-in-out infinite' },
    },
  },
}
