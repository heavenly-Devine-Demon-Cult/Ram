import { useEffect, useState } from 'react';
import { Menu, X } from 'lucide-react';
import type { NavItem } from '@/lib/site';

interface MobileMenuProps {
  items: NavItem[];
  githubUrl: string;
  homeUrl: string;
}

export default function MobileMenu({ items, githubUrl, homeUrl }: MobileMenuProps) {
  const [open, setOpen] = useState(false);

  useEffect(() => {
    if (!open) return;
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.key === 'Escape') setOpen(false);
    };
    window.addEventListener('keydown', onKey);
    const previous = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    return () => {
      window.removeEventListener('keydown', onKey);
      document.body.style.overflow = previous;
    };
  }, [open]);

  return (
    <div className="md:hidden">
      <button
        type="button"
        onClick={() => setOpen(true)}
        aria-label="Open navigation menu"
        aria-expanded={open}
        className="inline-flex h-9 w-9 items-center justify-center rounded-md border border-border bg-bg-elevated text-text-muted hover:text-text"
      >
        <Menu size={17} />
      </button>

      {open && (
        <div
          className="fixed inset-0 z-[70] bg-bg md:hidden"
          role="dialog"
          aria-modal="true"
          aria-label="Navigation"
        >
          <div className="flex h-16 items-center justify-between border-b border-border px-5">
            <a
              href={homeUrl}
              onClick={() => setOpen(false)}
              className="flex items-center gap-2 font-mono text-sm font-semibold tracking-[0.2em] text-text"
            >
              <span
                className="flex h-6 w-6 items-center justify-center rounded-md bg-accent font-devanagari text-xs text-accent-contrast"
                aria-hidden="true"
              >
                र
              </span>
              RAM
            </a>
            <button
              type="button"
              onClick={() => setOpen(false)}
              aria-label="Close navigation menu"
              className="inline-flex h-9 w-9 items-center justify-center rounded-md border border-border text-text-muted"
            >
              <X size={17} />
            </button>
          </div>
          <nav className="flex flex-col px-5 py-6" aria-label="Mobile primary">
            {items.map((item) => (
              <a
                key={item.href}
                href={item.href}
                onClick={() => setOpen(false)}
                className="border-b border-border py-4 text-lg font-medium text-text transition-colors hover:text-accent"
              >
                {item.label}
              </a>
            ))}
            <a
              href={githubUrl}
              target="_blank"
              rel="noreferrer"
              className="mt-6 inline-flex items-center justify-center rounded-md border border-border-strong px-4 py-2.5 text-sm font-medium text-text"
            >
              GitHub Repository
            </a>
          </nav>
        </div>
      )}
    </div>
  );
}
