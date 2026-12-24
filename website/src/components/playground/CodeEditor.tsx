import { useMemo, useRef, type CSSProperties, type KeyboardEvent } from 'react';
import { TOKEN_CLASS, tokenizeRam } from '@/features/playground/highlight';

interface CodeEditorProps {
  value: string;
  onChange: (value: string) => void;
  ariaLabel?: string;
  id?: string;
}

/**
 * A lightweight code editor: a transparent textarea layered over a
 * tokenized <pre>. Keeping the textarea native preserves selection, undo,
 * IME input and accessibility without shipping a heavy editor dependency.
 */
export default function CodeEditor({
  value,
  onChange,
  ariaLabel = 'RAM code editor',
  id = 'playground-editor',
}: CodeEditorProps) {
  const preRef = useRef<HTMLPreElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const tokens = useMemo(() => tokenizeRam(value), [value]);

  function syncScroll() {
    const textarea = textareaRef.current;
    const pre = preRef.current;
    if (!textarea || !pre) return;
    pre.scrollTop = textarea.scrollTop;
    pre.scrollLeft = textarea.scrollLeft;
  }

  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key === 'Tab') {
      event.preventDefault();
      const target = event.currentTarget;
      const start = target.selectionStart;
      const end = target.selectionEnd;
      const next = `${value.slice(0, start)}  ${value.slice(end)}`;
      onChange(next);
      requestAnimationFrame(() => {
        target.selectionStart = target.selectionEnd = start + 2;
      });
    }
  }

  const editorStyle: CSSProperties = {
    fontFamily: 'var(--font-mono)',
    fontSize: '13px',
    lineHeight: '1.7',
    tabSize: 2,
    padding: '1.1rem 1.25rem',
    whiteSpace: 'pre',
  };

  return (
    <div className="relative min-h-[24rem] flex-1 overflow-hidden bg-[#141713]">
      <pre
        ref={preRef}
        aria-hidden="true"
        className="pointer-events-none absolute inset-0 m-0 overflow-hidden text-[#e6e4dc]"
        style={editorStyle}
      >
        {tokens.map((token, index) => (
          <span key={index} className={TOKEN_CLASS[token.type]}>
            {token.value}
          </span>
        ))}
        {value.endsWith('\n') || value === '' ? ' ' : ''}
      </pre>
      <textarea
        ref={textareaRef}
        id={id}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        onScroll={syncScroll}
        onKeyDown={onKeyDown}
        aria-label={ariaLabel}
        spellCheck={false}
        autoCapitalize="off"
        autoCorrect="off"
        wrap="off"
        className="absolute inset-0 h-full w-full resize-none overflow-auto border-0 bg-transparent text-transparent caret-[#f0ede4] outline-none placeholder:text-[#8d948a] selection:bg-[#5b6b55]/50"
        style={editorStyle}
      />
    </div>
  );
}
