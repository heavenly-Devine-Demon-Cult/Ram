import { useEffect, useMemo, useState } from 'react';
import { Check, Copy, Play, RotateCcw } from 'lucide-react';
import CodeEditor from './CodeEditor';
import OutputPanel from './OutputPanel';
import { getRuntime, type RamRunResult } from '@/features/playground/runtime';
import type { PlaygroundExample } from '@/features/playground/types';

interface PlaygroundProps {
  examples: PlaygroundExample[];
}

export default function Playground({ examples }: PlaygroundProps) {
  const [exampleId, setExampleId] = useState(examples[0]?.id ?? '');
  const [code, setCode] = useState(examples[0]?.code ?? '');
  const [copied, setCopied] = useState(false);
  const [available, setAvailable] = useState(false);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<RamRunResult | null>(null);

  const runtime = useMemo(() => getRuntime(), []);

  useEffect(() => {
    let active = true;
    runtime
      .isAvailable()
      .then((value) => {
        if (active) setAvailable(value);
      })
      .catch(() => {
        if (active) setAvailable(false);
      });
    return () => {
      active = false;
    };
  }, [runtime]);

  const selectedExample = examples.find((example) => example.id === exampleId) ?? examples[0];
  const isModified = selectedExample ? code !== selectedExample.code : false;
  const lineCount = code.split('\n').length;

  function chooseExample(id: string) {
    const next = examples.find((example) => example.id === id);
    if (!next) return;
    setExampleId(id);
    setCode(next.code);
    setResult(null);
    setCopied(false);
  }

  function resetCode() {
    if (selectedExample) {
      setCode(selectedExample.code);
      setResult(null);
    }
  }

  async function copyCode() {
    try {
      await navigator.clipboard.writeText(code);
    } catch {
      const area = document.createElement('textarea');
      area.value = code;
      area.style.position = 'fixed';
      area.style.opacity = '0';
      document.body.appendChild(area);
      area.select();
      document.execCommand('copy');
      document.body.removeChild(area);
    }
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1800);
  }

  async function runCode() {
    if (!available || running) return;
    setRunning(true);
    try {
      const output = await runtime.run(code, []);
      setResult(output);
    } catch (error) {
      setResult({
        ok: false,
        stdout: '',
        stderr: error instanceof Error ? error.message : 'Runtime error',
        exitCode: 1,
      });
    } finally {
      setRunning(false);
    }
  }

  return (
    <div className="grid gap-4">
      <div className="flex flex-wrap items-center gap-2">
        <label htmlFor="playground-example" className="sr-only">
          Example program
        </label>
        <select
          id="playground-example"
          value={exampleId}
          onChange={(event) => chooseExample(event.target.value)}
          className="h-9 max-w-full rounded-md border border-border bg-bg-elevated px-3 text-[13px] font-medium text-text outline-none transition-colors hover:border-border-strong"
        >
          {examples.map((example) => (
            <option key={example.id} value={example.id}>
              {example.title}
            </option>
          ))}
        </select>

        <div className="ml-auto flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={copyCode}
            className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-bg-elevated px-3 text-[13px] font-medium text-text-muted transition-colors hover:border-border-strong hover:text-text"
          >
            {copied ? <Check size={14} className="text-success" /> : <Copy size={14} />}
            {copied ? 'Copied' : 'Copy'}
          </button>
          <button
            type="button"
            onClick={resetCode}
            disabled={!isModified}
            className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-bg-elevated px-3 text-[13px] font-medium text-text-muted transition-colors hover:border-border-strong hover:text-text disabled:cursor-not-allowed disabled:opacity-45"
          >
            <RotateCcw size={14} />
            Reset
          </button>
          <button
            type="button"
            onClick={runCode}
            disabled={!available || running}
            title={
              available ? 'Run program' : 'Browser execution is not available yet'
            }
            className="inline-flex h-9 items-center gap-1.5 rounded-md bg-accent px-3.5 text-[13px] font-medium text-accent-contrast transition-colors hover:bg-accent-hover disabled:cursor-not-allowed disabled:opacity-50"
          >
            <Play size={14} />
            {running ? 'Running…' : 'Run'}
          </button>
        </div>
      </div>

      {selectedExample?.description && (
        <p className="text-sm text-text-muted">{selectedExample.description}</p>
      )}

      <div className="grid gap-4 lg:grid-cols-[1.4fr_1fr]">
        <div className="flex overflow-hidden rounded-md border border-code-border bg-[#141713]">
          <div className="flex min-w-0 flex-1 flex-col">
            <div className="flex items-center justify-between border-b border-code-border bg-[#191c18] px-4 py-2">
              <div className="flex items-center gap-2">
                <span className="flex gap-1.5" aria-hidden="true">
                  <span className="h-2 w-2 rounded-full bg-[#3f443c]"></span>
                  <span className="h-2 w-2 rounded-full bg-[#3f443c]"></span>
                  <span className="h-2 w-2 rounded-full bg-accent/70"></span>
                </span>
                <span className="font-mono text-[11px] text-[#9aa093]">
                  {selectedExample?.title ?? 'untitled'}.ram
                </span>
              </div>
              <span className="font-mono text-[11px] text-[#7c8578]">
                {lineCount} {lineCount === 1 ? 'line' : 'lines'}
              </span>
            </div>
            <div className="relative flex min-h-[24rem] flex-1 flex-col">
              <CodeEditor value={code} onChange={setCode} />
            </div>
          </div>
        </div>

        <OutputPanel
          available={available}
          running={running}
          result={result}
          runtimeLabel={runtime.label}
          runtimeDescription={runtime.description}
        />
      </div>
    </div>
  );
}
