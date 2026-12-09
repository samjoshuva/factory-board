import type { Config } from 'tailwindcss';

// tokens.css defines each token as a plain hex value (e.g. `--primary: #1a1a1a`)
// for readability. This CSS Color 4 relative-color syntax lets Tailwind still
// substitute `<alpha-value>` for opacity modifiers like `bg-primary/5`.
const withAlpha = (cssVar: string) => `rgb(from var(${cssVar}) r g b / <alpha-value>)`;

// Shared Tailwind preset (ADR-0092): both apps read the same semantic tokens, type scale and plugins.
const preset: Partial<Config> = {
  theme: {
    extend: {
      // Typography reads the semantic tokens, so `.prose` follows light and dark on its own:
      // no `dark:prose-invert` needed (docs/design-system.md, rule 9).
      typography: {
        DEFAULT: {
          css: {
            '--tw-prose-body': 'var(--foreground)',
            '--tw-prose-headings': 'var(--foreground)',
            '--tw-prose-lead': 'var(--muted-foreground)',
            '--tw-prose-links': 'var(--link)',
            '--tw-prose-bold': 'var(--foreground)',
            '--tw-prose-counters': 'var(--muted-foreground)',
            '--tw-prose-bullets': 'var(--muted-foreground)',
            '--tw-prose-hr': 'var(--border)',
            '--tw-prose-quotes': 'var(--foreground)',
            '--tw-prose-quote-borders': 'var(--border)',
            '--tw-prose-captions': 'var(--muted-foreground)',
            '--tw-prose-kbd': 'var(--foreground)',
            '--tw-prose-code': 'var(--foreground)',
            '--tw-prose-pre-code': 'var(--foreground)',
            '--tw-prose-pre-bg': 'var(--muted)',
            '--tw-prose-th-borders': 'var(--border)',
            '--tw-prose-td-borders': 'var(--border)',
          },
        },
      },
      fontFamily: {
        // Northlight (ADR-0101): Geist for everything, Geist Mono for small
        // uppercase labels, dates and figures. `display` is kept as an alias of
        // sans so existing `font-display` titles need no edit.
        sans: ['var(--font-sans)', 'system-ui', 'sans-serif'],
        display: ['var(--font-sans)', 'system-ui', 'sans-serif'],
        mono: ['var(--font-mono)', 'ui-monospace', 'SFMono-Regular', 'monospace'],
      },
      // A step down from Tailwind's default scale, applied once here so every
      // text-xs/sm/base/... utility across the app shrinks consistently
      // instead of editing font sizes file by file.
      fontSize: {
        xs: ['0.6875rem', { lineHeight: '1rem' }],
        sm: ['0.8125rem', { lineHeight: '1.125rem' }],
        base: ['0.9375rem', { lineHeight: '1.375rem' }],
        lg: ['1.0625rem', { lineHeight: '1.625rem' }],
        xl: ['1.125rem', { lineHeight: '1.625rem' }],
        '2xl': ['1.375rem', { lineHeight: '1.875rem' }],
        '3xl': ['1.625rem', { lineHeight: '2rem' }],
        '4xl': ['2rem', { lineHeight: '2.25rem' }],
        '5xl': ['2.625rem', { lineHeight: '1' }],
        '6xl': ['3.25rem', { lineHeight: '1' }],
        '7xl': ['3.875rem', { lineHeight: '1' }],
        '8xl': ['5.125rem', { lineHeight: '1' }],
        '9xl': ['6.75rem', { lineHeight: '1' }],
      },
      colors: {
        border: withAlpha('--border'),
        input: withAlpha('--input'),
        ring: withAlpha('--ring'),
        // The shell and sidebar sit on the canvas; content floats above it.
        canvas: withAlpha('--canvas'),
        background: withAlpha('--background'),
        foreground: withAlpha('--foreground'),
        primary: {
          DEFAULT: withAlpha('--primary'),
          foreground: withAlpha('--primary-foreground'),
        },
        link: withAlpha('--link'),
        // Stamps only (Sent / Accepted / Signed / Won) — see components/Stamp.tsx.
        stamp: withAlpha('--stamp'),
        'status-warning': {
          DEFAULT: withAlpha('--status-warning'),
          fg: withAlpha('--status-warning-fg'),
          muted: withAlpha('--status-warning-muted'),
          border: withAlpha('--status-warning-border'),
        },
        'status-success': {
          DEFAULT: withAlpha('--status-success'),
          fg: withAlpha('--status-success-fg'),
          muted: withAlpha('--status-success-muted'),
          border: withAlpha('--status-success-border'),
        },
        'status-info': {
          DEFAULT: withAlpha('--status-info'),
          fg: withAlpha('--status-info-fg'),
          muted: withAlpha('--status-info-muted'),
          border: withAlpha('--status-info-border'),
        },
        'status-danger': {
          DEFAULT: withAlpha('--status-danger'),
          fg: withAlpha('--status-danger-fg'),
          muted: withAlpha('--status-danger-muted'),
          border: withAlpha('--status-danger-border'),
        },
        'label-purple': {
          DEFAULT: withAlpha('--label-purple'),
          muted: withAlpha('--label-purple-muted'),
          border: withAlpha('--label-purple-border'),
        },
        'label-pink': {
          DEFAULT: withAlpha('--label-pink'),
          muted: withAlpha('--label-pink-muted'),
          border: withAlpha('--label-pink-border'),
        },
        'label-teal': {
          DEFAULT: withAlpha('--label-teal'),
          muted: withAlpha('--label-teal-muted'),
          border: withAlpha('--label-teal-border'),
        },
        secondary: {
          DEFAULT: withAlpha('--secondary'),
          foreground: withAlpha('--secondary-foreground'),
        },
        destructive: {
          DEFAULT: withAlpha('--destructive'),
          foreground: withAlpha('--destructive-foreground'),
        },
        muted: {
          DEFAULT: withAlpha('--muted'),
          foreground: withAlpha('--muted-foreground'),
        },
        accent: {
          DEFAULT: withAlpha('--accent'),
          foreground: withAlpha('--accent-foreground'),
        },
        popover: {
          DEFAULT: withAlpha('--popover'),
          foreground: withAlpha('--popover-foreground'),
        },
        card: {
          DEFAULT: withAlpha('--card'),
          foreground: withAlpha('--card-foreground'),
        },
      },
      borderRadius: {
        lg: 'var(--radius)',
        md: 'calc(var(--radius) - 2px)',
        sm: 'calc(var(--radius) - 4px)',
      },
      boxShadow: {
        card: 'var(--shadow-card)',
      },
      keyframes: {
        stamp: {
          '0%': { transform: 'scale(1.7) rotate(-9deg)', opacity: '0' },
          '60%': { transform: 'scale(0.96) rotate(-3deg)', opacity: '1' },
          '100%': { transform: 'scale(1) rotate(-3deg)', opacity: '1' },
        },
        pop: {
          '0%': { transform: 'scale(0.6)', opacity: '0' },
          '60%': { transform: 'scale(1.08)' },
          '100%': { transform: 'scale(1)', opacity: '1' },
        },
        'accordion-down': {
          from: { height: '0' },
          to: { height: 'var(--radix-accordion-content-height)' },
        },
        'accordion-up': {
          from: { height: 'var(--radix-accordion-content-height)' },
          to: { height: '0' },
        },
        // Marketing LogoMarquee: the track holds two copies, so -50% loops seamlessly.
        marquee: {
          from: { transform: 'translateX(0)' },
          to: { transform: 'translateX(-50%)' },
        },
        // Marketing mocks: text-caret blink and a soft pulse ring on the primary action.
        blink: {
          '0%, 49%': { opacity: '1' },
          '50%, 100%': { opacity: '0' },
        },
        'ring-pulse': {
          '0%': { boxShadow: '0 0 0 0 color-mix(in srgb, var(--primary) 40%, transparent)' },
          '70%, 100%': { boxShadow: '0 0 0 8px transparent' },
        },
      },
      animation: {
        pop: 'pop 220ms cubic-bezier(0.22,1,0.36,1)',
        stamp: 'stamp 380ms cubic-bezier(0.22,1,0.36,1) both',
        'accordion-down': 'accordion-down 200ms ease-out',
        'accordion-up': 'accordion-up 200ms ease-out',
        marquee: 'marquee 40s linear infinite',
        blink: 'blink 1.1s step-end infinite',
        'ring-pulse': 'ring-pulse 2.4s ease-out infinite',
      },
    },
  },
  plugins: [
    require('tailwindcss-animate'),
    require('@tailwindcss/typography'),
    require('@tailwindcss/container-queries'),
  ],
};

export default preset;
