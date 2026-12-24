import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from 'react';
import { createPortal } from 'react-dom';
import { Search, ArrowRight, FileText, X } from 'lucide-react';
import { extractSnippet, searchEntries, type SearchEntry } from '@/features/search/search';

interface SearchDialogProps {
  indexUrl: string;
  baseUrl: string;
}

export default function SearchDialog({ indexUrl, baseUrl }: SearchDialogProps) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [entries, setEntries] = useState<SearchEntry[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);

  const results = useMemo(() => searchEntries(entries, query), [entries, query]);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      const target = event.target as HTMLElement | null;
      const typing =
        target?.tagName === 'INPUT' || target?.tagName === 'TEXTAREA' || target?.isContentEditable;
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        setOpen((value) => !value);
      } else if (event.key === '/' && !typing && !open) {
        event.preventDefault();
        setOpen(true);
      } else if (event.key === 'Escape' && open) {
        setOpen(false);
      }
    }
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const previous = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    requestAnimationFrame(() => inputRef.current?.focus());
    if (!loaded) {
      fetch(indexUrl)
        .then((res) => (res.ok ? res.json() : Promise.reject(new Error('index unavailable'))))
        .then((data: SearchEntry[]) => {
          setEntries(Array.isArray(data) ? data : []);
          setLoaded(true);
        })
        .catch(() => {
          setEntries([]);
          setLoaded(true);
        });
    }
    return () => {
      document.body.style.overflow = previous;
    };
  }, [open, loaded, indexUrl]);

  useEffect(() => {
    setActive(0);
  }, [query]);

  function close() {
    setOpen(false);
    setQuery('');
    triggerRef.current?.focus();
  }

  function go(href: string) {
    setOpen(false);
    window.location.href = href;
  }

  function onInputKeyDown(event: ReactKeyboardEvent<HTMLInputElement>) {
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      setActive((value) => Math.min(value + 1, Math.max(results.length - 1, 0)));
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      setActive((value) => Math.max(value - 1, 0));
    } else if (event.key === 'Enter' && results[active]) {
      event.preventDefault();
      go(`${baseUrl}${results[active].href}`);
    }
  }

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        onClick={() => setOpen(true)}
        className="inline-flex h-9 items-center gap-2 rounded-md border border-border bg-bg-elevated px-2.5 text-[13px] text-text-muted transition-colors hover:border-border-strong hover:text-text"
        aria-label="Search documentation"
      >
        <Search size={14} strokeWidth={1.9} />
        <span className="hidden lg:inline">Search</span>
        <kbd className="hidden items-center gap-0.5 rounded border border-border bg-bg-subtle px-1.5 py-0.5 font-mono text-[10px] text-text-faint lg:inline-flex">
          <span className="text-[11px]">⌘</span>K
        </kbd>
      </button>

      {open &&
        createPortal(
        <div
          className="fixed inset-0 z-[80] flex items-start justify-center overflow-y-auto bg-black/45 px-4 pb-6 pt-12 backdrop-blur-[2px] sm:pt-20"
          role="presentation"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget) close();
          }}
        >
          <div
            role="dialog"
            aria-modal="true"
            aria-label="Search documentation"
            className="flex max-h-full w-full max-w-xl flex-col overflow-hidden rounded-lg border border-border-strong bg-bg-elevated shadow-2xl"
          >
            <div className="flex shrink-0 items-center gap-3 border-b border-border px-4">
              <Search size={16} className="shrink-0 text-text-faint" strokeWidth={1.9} />
              <input
                ref={inputRef}
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                onKeyDown={onInputKeyDown}
                placeholder="Search docs, builtins, syntax…"
                aria-label="Search query"
                className="h-12 flex-1 bg-transparent text-sm text-text outline-none placeholder:text-text-faint"
              />
              <button
                type="button"
                onClick={close}
                aria-label="Close search"
                className="rounded p-1 text-text-faint hover:text-text"
              >
                <X size={16} />
              </button>
            </div>

            <div className="min-h-0 flex-1 overflow-y-auto p-2">
              {!query && (
                <p className="px-3 py-4 text-sm text-text-muted">
                  Type to search documentation. Try{' '}
                  <button
                    type="button"
                    className="font-mono text-accent hover:underline"
                    onClick={() => setQuery('enum')}
                  >
                    enum
                  </button>
                  ,{' '}
                  <button
                    type="button"
                    className="font-mono text-accent hover:underline"
                    onClick={() => setQuery('println')}
                  >
                    println
                  </button>{' '}
                  or{' '}
                  <button
                    type="button"
                    className="font-mono text-accent hover:underline"
                    onClick={() => setQuery('import')}
                  >
                    import
                  </button>
                  .
                </p>
              )}
              {query && results.length === 0 && (
                <p className="px-3 py-4 text-sm text-text-muted">
                  No results for “{query}”.
                </p>
              )}
              {results.length > 0 && (
                <ul role="listbox" aria-label="Search results" className="space-y-0.5">
                  {results.map((result, index) => (
                    <li key={result.href} role="option" aria-selected={index === active}>
                      <button
                        type="button"
                        onMouseEnter={() => setActive(index)}
                        onClick={() => go(`${baseUrl}${result.href}`)}
                        className={`flex w-full items-start gap-3 rounded-md px-3 py-2.5 text-left transition-colors ${
                          index === active ? 'bg-bg-subtle' : 'hover:bg-bg-subtle/60'
                        }`}
                      >
                        <FileText size={15} className="mt-0.5 shrink-0 text-text-faint" />
                        <span className="min-w-0 flex-1">
                          <span className="flex items-baseline justify-between gap-3">
                            <span className="truncate text-sm font-medium text-text">
                              {result.title}
                            </span>
                            <span className="shrink-0 text-[11px] text-text-faint">
                              {result.section}
                            </span>
                          </span>
                          <span className="mt-0.5 line-clamp-2 block text-xs leading-relaxed text-text-muted">
                            {extractSnippet(result.text || result.description, query)}
                          </span>
                        </span>
                        <ArrowRight
                          size={14}
                          className={`mt-1 shrink-0 text-accent ${index === active ? 'opacity-100' : 'opacity-0'}`}
                        />
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </div>
            <div className="flex items-center justify-between border-t border-border px-4 py-2 text-[11px] text-text-faint">
              <span>↑↓ to navigate · Enter to open · Esc to close</span>
              <span className="font-mono">{entries.length || '—'} pages indexed</span>
            </div>
          </div>
        </div>,
        document.body,
      )}
    </>
  );
}
