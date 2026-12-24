export type PlaygroundExample = {
  id: string;
  title: string;
  description?: string;
  code: string;
};

export interface RamRunResult {
  ok: boolean;
  stdout: string;
  stderr: string;
  exitCode: number;
}

export interface RamRuntime {
  id: string;
  label: string;
  description: string;
  /** Resolves availability (e.g. after loading a WASM module). */
  isAvailable(): Promise<boolean>;
  /**
   * Execute RAM source. Only call when isAvailable() resolves to true.
   * A future implementation will instantiate the compiler/interpreter as
   * WebAssembly and capture stdout/stderr.
   */
  run(code: string, args?: string[]): Promise<RamRunResult>;
}

/**
 * Current placeholder runtime. Browser execution of RAM is not shipped yet,
 * so the playground never pretends to run code. A future WASM runtime only
 * needs to implement RamRuntime and be returned by getRuntime().
 */
const unavailableRuntime: RamRuntime = {
  id: 'editor-only',
  label: 'Editor only',
  description:
    'The browser runtime is not available yet. Code is highlighted and editable, but it is not executed here.',
  async isAvailable() {
    return false;
  },
  async run() {
    return {
      ok: false,
      stdout: '',
      stderr: 'Browser execution of RAM is not available yet.',
      exitCode: 1,
    };
  },
};

let registeredRuntime: RamRuntime | null = null;

/** Register a future runtime (for example a WebAssembly build of RAM). */
export function registerRuntime(runtime: RamRuntime): void {
  registeredRuntime = runtime;
}

export function getRuntime(): RamRuntime {
  return registeredRuntime ?? unavailableRuntime;
}
