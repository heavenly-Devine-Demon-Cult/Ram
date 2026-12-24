import { Info, Terminal } from 'lucide-react';
import type { RamRunResult } from '@/features/playground/runtime';

interface OutputPanelProps {
  available: boolean;
  running: boolean;
  result: RamRunResult | null;
  runtimeLabel: string;
  runtimeDescription: string;
}

export default function OutputPanel({
  available,
  running,
  result,
  runtimeLabel,
  runtimeDescription,
}: OutputPanelProps) {
  return (
    <section
      aria-label="Program output"
      className="flex min-h-[14rem] flex-col overflow-hidden rounded-md border border-code-border bg-[#141713] lg:min-h-0"
    >
      <header className="flex items-center justify-between gap-3 border-b border-code-border bg-[#191c18] px-4 py-2.5">
        <div className="flex items-center gap-2 text-[12px] font-medium text-[#c9cdc4]">
          <Terminal size={14} className="text-[#9aa093]" />
          Output
        </div>
        <span className="inline-flex items-center gap-1.5 rounded-full border border-[#333830] bg-[#1e221d] px-2 py-0.5 text-[10.5px] font-medium text-[#aab0a4]">
          <span
            className={`h-1.5 w-1.5 rounded-full ${available ? 'bg-[#7dba92]' : 'bg-[#d6a957]'}`}
            aria-hidden="true"
          />
          {runtimeLabel}
        </span>
      </header>

      <div className="flex flex-1 flex-col justify-center gap-3 p-5 font-mono text-[12.5px] leading-relaxed text-[#aab0a4]">
        {!available && !result && (
          <div className="max-w-md space-y-2.5">
            <p className="flex items-start gap-2 text-[#d5d8cf]">
              <Info size={15} className="mt-0.5 shrink-0 text-[#d6a957]" />
              <span>Browser execution is not available yet.</span>
            </p>
            <p className="text-[#8d948a]">{runtimeDescription}</p>
            <p className="text-[#8d948a]">
              This playground is an editor-only preview: code is highlighted and editable, but no
              output is generated here. To run programs today, build the CLI from the repository and
              use <span className="text-[#c9cdc4]">ram run file.ram</span> or{' '}
              <span className="text-[#c9cdc4]">ram build file.ram</span>.
            </p>
            <p className="text-[12px] text-[#7c8578]">
              The interface is wired to a runtime adapter so a future WebAssembly RAM runtime can
              be plugged in without redesigning this page.
            </p>
          </div>
        )}

        {running && <p className="text-[#8d948a]">Running…</p>}

        {result && (
          <div className="space-y-3">
            <pre className="m-0 whitespace-pre-wrap break-words font-mono text-[#d5d8cf]">
              {result.stdout || (result.ok ? '' : '')}
            </pre>
            {result.stderr && (
              <pre className="m-0 whitespace-pre-wrap break-words font-mono text-[#de7f70]">
                {result.stderr}
              </pre>
            )}
            <p className="text-[11px] text-[#7c8578]">
              exited with status {result.exitCode}
            </p>
          </div>
        )}
      </div>
    </section>
  );
}
