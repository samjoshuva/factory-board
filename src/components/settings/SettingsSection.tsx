import type { ReactNode } from "react";

/** One Settings section: a header with its title and what it covers, then the settings in a readable column. */
export function SettingsSection({ title, intro, actions, children }: { title: string; intro: string; actions?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b px-4 py-3 sm:px-6">
        <h2 className="text-xl font-semibold">{title}</h2>
        <span className="flex-1" />
        {actions}
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-4 py-6 sm:px-6">
        <div className="mx-auto flex max-w-2xl flex-col gap-8 pb-16">
          <p className="max-w-[65ch] text-sm text-muted-foreground">{intro}</p>
          {children}
        </div>
      </div>
    </div>
  );
}

/** A titled group inside a section. */
export function SettingsGroup({ title, children, id }: { title: string; children: ReactNode; id?: string }) {
  return (
    <section aria-labelledby={id ? `${id}-title` : undefined} className="flex flex-col gap-3 border-t pt-6 first-of-type:border-t-0 first-of-type:pt-0">
      <h3 id={id ? `${id}-title` : undefined} className="text-base font-semibold">
        {title}
      </h3>
      {children}
    </section>
  );
}
