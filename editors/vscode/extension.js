'use strict';

const vscode = require('vscode');
const cp = require('child_process');

class LspClient {
    constructor(context, output) {
        this.context = context;
        this.output = output;
        this.proc = null;
        this.seq = 1;
        this.pending = new Map();
        this.buffer = Buffer.alloc(0);
        this.ready = null;
        this.queue = [];
        this.diagnostics = vscode.languages.createDiagnosticCollection('ram');
        context.subscriptions.push(this.diagnostics, { dispose: () => this.stop() });
    }

    workspaceRoot() {
        const folders = vscode.workspace.workspaceFolders;
        return folders && folders.length ? folders[0].uri.fsPath : undefined;
    }

    start() {
        if (this.ready) {
            return this.ready;
        }
        const command = vscode.workspace.getConfiguration('ram').get('serverPath', 'ram');
        const root = this.workspaceRoot();
        try {
            this.proc = cp.spawn(command, ['lsp'], {
                cwd: root,
                stdio: ['pipe', 'pipe', 'pipe'],
            });
        } catch (err) {
            vscode.window.showWarningMessage(`RAM language server failed to start: ${err.message}`);
            return Promise.reject(err);
        }
        this.proc.stdout.on('data', (chunk) => this.onData(chunk));
        this.proc.stderr.on('data', (chunk) => this.output.append(chunk.toString()));
        this.proc.on('error', (err) => {
            this.output.appendLine(`RAM language server error: ${err.message}`);
            vscode.window.showWarningMessage(`RAM language server failed: ${err.message}`);
            this.failPending(err);
        });
        this.proc.on('exit', (code) => {
            this.output.appendLine(`RAM language server exited (${code})`);
            this.proc = null;
            this.ready = null;
            this.failPending(new Error(`ram lsp exited (${code})`));
        });

        this.ready = this.rawRequest('initialize', {
            processId: process.pid,
            rootUri: root ? vscode.Uri.file(root).toString() : null,
            capabilities: {
                textDocument: {
                    synchronization: { didSave: true },
                    formatting: {},
                    completion: { completionItem: { snippetSupport: false } },
                },
                workspace: {},
            },
        }).then(() => {
            this.sendRaw({ jsonrpc: '2.0', method: 'initialized', params: {} });
            for (const queued of this.queue) {
                this.sendRaw(queued);
            }
            this.queue = [];
            return true;
        }).catch((err) => {
            this.ready = null;
            throw err;
        });
        return this.ready;
    }

    failPending(err) {
        for (const [, pending] of this.pending) {
            pending.reject(err);
        }
        this.pending.clear();
    }

    sendRaw(message) {
        if (!this.proc) {
            return;
        }
        const body = Buffer.from(JSON.stringify(message), 'utf8');
        const header = Buffer.from(`Content-Length: ${body.length}\r\n\r\n`, 'utf8');
        this.proc.stdin.write(Buffer.concat([header, body]));
    }

    rawRequest(method, params) {
        return new Promise((resolve, reject) => {
            const id = this.seq++;
            this.pending.set(id, { resolve, reject });
            this.sendRaw({ jsonrpc: '2.0', id, method, params });
        });
    }

    request(method, params) {
        return this.start().then(() => this.rawRequest(method, params));
    }

    notify(method, params) {
        const message = { jsonrpc: '2.0', method, params };
        if (!this.ready) {
            this.queue.push(message);
            this.start().catch((err) => {
                this.output.appendLine(`RAM language server notification failed: ${err.message}`);
            });
            return;
        }
        this.start().then(() => this.sendRaw(message), () => {});
    }

    onData(chunk) {
        this.buffer = Buffer.concat([this.buffer, chunk]);
        while (true) {
            const sep = this.buffer.indexOf('\r\n\r\n');
            if (sep < 0) {
                return;
            }
            const header = this.buffer.slice(0, sep).toString('utf8');
            let length = -1;
            for (const line of header.split('\r\n')) {
                const idx = line.indexOf(':');
                if (idx > 0 && line.slice(0, idx).toLowerCase() === 'content-length') {
                    length = parseInt(line.slice(idx + 1).trim(), 10);
                }
            }
            if (!Number.isFinite(length) || length < 0) {
                this.output.appendLine('RAM language server sent a malformed header');
                this.buffer = Buffer.alloc(0);
                return;
            }
            const total = sep + 4 + length;
            if (this.buffer.length < total) {
                return;
            }
            const body = this.buffer.slice(sep + 4, total).toString('utf8');
            this.buffer = this.buffer.slice(total);
            try {
                this.handleMessage(JSON.parse(body));
            } catch (err) {
                this.output.appendLine(`RAM language server JSON error: ${err.message}`);
            }
        }
    }

    handleMessage(message) {
        if (message.id !== undefined && (Object.prototype.hasOwnProperty.call(message, 'result') || message.error)) {
            const pending = this.pending.get(message.id);
            if (pending) {
                this.pending.delete(message.id);
                if (message.error) {
                    pending.reject(new Error(message.error.message || 'LSP error'));
                } else {
                    pending.resolve(message.result);
                }
            }
            return;
        }
        if (message.method === 'textDocument/publishDiagnostics' && message.params) {
            const params = message.params;
            const diagnostics = (params.diagnostics || []).map((d) => {
                const severity = d.severity === 1
                    ? vscode.DiagnosticSeverity.Error
                    : d.severity === 2
                        ? vscode.DiagnosticSeverity.Warning
                        : vscode.DiagnosticSeverity.Information;
                const diag = new vscode.Diagnostic(
                    new vscode.Range(
                        d.range.start.line,
                        d.range.start.character,
                        d.range.end.line,
                        d.range.end.character,
                    ),
                    d.message,
                    severity,
                );
                diag.code = d.code;
                diag.source = d.source || 'ram';
                return diag;
            });
            this.diagnostics.set(vscode.Uri.parse(params.uri), diagnostics);
        }
    }

    stop() {
        if (!this.proc) {
            return;
        }
        try {
            this.sendRaw({ jsonrpc: '2.0', id: this.seq++, method: 'shutdown', params: null });
            this.sendRaw({ jsonrpc: '2.0', method: 'exit', params: null });
        } catch (_) {
            // The server may already be gone.
        }
        this.proc = null;
        this.ready = null;
    }
}

function toRange(range) {
    return new vscode.Range(
        range.start.line,
        range.start.character,
        range.end.line,
        range.end.character,
    );
}

function activate(context) {
    const output = vscode.window.createOutputChannel('RAM Language Server');
    context.subscriptions.push(output);
    const client = new LspClient(context, output);
    client.start().catch((err) => {
        output.appendLine(`RAM language server failed to start: ${err.message}`);
    });

    const isRam = (doc) => doc && doc.languageId === 'ram';
    context.subscriptions.push(
        vscode.workspace.onDidOpenTextDocument((doc) => {
            if (!isRam(doc)) {
                return;
            }
            client.notify('textDocument/didOpen', {
                textDocument: {
                    uri: doc.uri.toString(),
                    languageId: doc.languageId,
                    version: doc.version,
                    text: doc.getText(),
                },
            });
        }),
        vscode.workspace.onDidChangeTextDocument((event) => {
            if (!isRam(event.document)) {
                return;
            }
            client.notify('textDocument/didChange', {
                textDocument: {
                    uri: event.document.uri.toString(),
                    version: event.document.version,
                },
                contentChanges: [{ text: event.document.getText() }],
            });
        }),
        vscode.workspace.onDidCloseTextDocument((doc) => {
            if (!isRam(doc)) {
                return;
            }
            client.notify('textDocument/didClose', {
                textDocument: { uri: doc.uri.toString() },
            });
            client.diagnostics.delete(doc.uri);
        }),
        vscode.workspace.onDidSaveTextDocument((doc) => {
            if (!isRam(doc)) {
                return;
            }
            client.notify('textDocument/didSave', {
                textDocument: { uri: doc.uri.toString() },
            });
        }),
        vscode.languages.registerDocumentFormattingEditProvider('ram', {
            provideDocumentFormattingEdits(document) {
                return client.request('textDocument/formatting', {
                    textDocument: { uri: document.uri.toString() },
                    options: { tabSize: 4, insertSpaces: true },
                }).then(
                    (edits) => (edits || []).map((edit) => new vscode.TextEdit(toRange(edit.range), edit.newText)),
                    (err) => {
                        output.appendLine(`RAM formatting failed: ${err.message}`);
                        return [];
                    },
                );
            },
        }),
        vscode.languages.registerCompletionItemProvider('ram', {
            provideCompletionItems(document, position) {
                return client.request('textDocument/completion', {
                    textDocument: { uri: document.uri.toString() },
                    position: { line: position.line, character: position.character },
                }).then(
                    (result) => {
                        const items = Array.isArray(result) ? result : (result && result.items) || [];
                        return items.map((entry) => {
                            const kind = entry.kind === 14
                                ? vscode.CompletionItemKind.Keyword
                                : entry.kind === 3
                                    ? vscode.CompletionItemKind.Function
                                    : vscode.CompletionItemKind.Text;
                            const item = new vscode.CompletionItem(entry.label, kind);
                            item.detail = entry.detail;
                            return item;
                        });
                    },
                    (err) => {
                        output.appendLine(`RAM completion failed: ${err.message}`);
                        return [];
                    },
                );
            },
        }, ':', '.'),
    );

    // Open documents already present at activation (for example after reload).
    for (const doc of vscode.workspace.textDocuments) {
        if (isRam(doc)) {
            client.notify('textDocument/didOpen', {
                textDocument: {
                    uri: doc.uri.toString(),
                    languageId: doc.languageId,
                    version: doc.version,
                    text: doc.getText(),
                },
            });
        }
    }
}

function deactivate() {}

module.exports = { activate, deactivate };
