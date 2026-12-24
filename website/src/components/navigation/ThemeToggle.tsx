import { useEffect, useState } from 'react';
import { Moon, Sun } from 'lucide-react';
import { readTheme, toggleTheme, type Theme } from '@/features/themes/theme';

export default function ThemeToggle() {
  const [theme, setTheme] = useState<Theme>('light');
  const [mounted, setMounted] = useState(false);

  useEffect(() => {
    setTheme(readTheme());
    setMounted(true);
  }, []);

  return (
    <button
      type="button"
      onClick={() => setTheme(toggleTheme())}
      aria-label={mounted && theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme'}
      title={mounted && theme === 'dark' ? 'Light theme' : 'Dark theme'}
      className="inline-flex h-9 w-9 items-center justify-center rounded-md border border-border bg-bg-elevated text-text-muted transition-colors hover:border-border-strong hover:text-text"
    >
      {mounted && theme === 'dark' ? <Sun size={16} strokeWidth={1.8} /> : <Moon size={16} strokeWidth={1.8} />}
    </button>
  );
}
