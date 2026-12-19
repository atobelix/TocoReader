// Zero-dependency Node 24 headless Chrome CDP runner for sync_v7_icons.py.
// Usage: node cdp_eval.mjs <chromePath> <siteUrl> <scriptFile> <keysJsonFile> <outJsonFile>
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import net from 'node:net';

const [chromePath, siteUrl, scriptFile, keysJsonFile, outJsonFile] = process.argv.slice(2);
if (!chromePath || !siteUrl || !scriptFile || !keysJsonFile || !outJsonFile) {
    console.error('Usage: node cdp_eval.mjs <chromePath> <siteUrl> <scriptFile> <keysJsonFile> <outJsonFile>');
    process.exit(2);
}

function getFreePort() {
    return new Promise((resolve, reject) => {
        const srv = net.createServer();
        srv.listen(0, '127.0.0.1', () => {
            const { port } = srv.address();
            srv.close(() => resolve(port));
        });
        srv.on('error', reject);
    });
}

async function waitForDebugger(port, timeoutMs = 20000) {
    const start = Date.now();
    while (Date.now() - start < timeoutMs) {
        try {
            const res = await fetch(`http://127.0.0.1:${port}/json/list`);
            if (res.ok) {
                const pages = await res.json();
                const page = pages.find(p => p.type === 'page' && p.webSocketDebuggerUrl);
                if (page) return page.webSocketDebuggerUrl;
            }
        } catch (_) {}
        await new Promise(r => setTimeout(r, 150));
    }
    throw new Error('Timed out waiting for headless Chrome DevTools');
}

class CDPClient {
    constructor(wsUrl) {
        this.wsUrl = wsUrl;
        this.nextId = 1;
        this.pending = new Map();
        this.events = new Map();
    }
    connect() {
        return new Promise((resolve, reject) => {
            this.ws = new WebSocket(this.wsUrl);
            this.ws.addEventListener('open', () => resolve());
            this.ws.addEventListener('error', reject);
            this.ws.addEventListener('message', (ev) => {
                const msg = JSON.parse(ev.data);
                if (msg.id && this.pending.has(msg.id)) {
                    const { resolve, reject } = this.pending.get(msg.id);
                    this.pending.delete(msg.id);
                    if (msg.error) reject(new Error(msg.error.message || JSON.stringify(msg.error)));
                    else resolve(msg.result);
                } else if (msg.method && this.events.has(msg.method)) {
                    for (const fn of this.events.get(msg.method)) fn(msg.params);
                }
            });
        });
    }
    on(method, fn) {
        if (!this.events.has(method)) this.events.set(method, []);
        this.events.get(method).push(fn);
    }
    send(method, params = {}) {
        const id = this.nextId++;
        return new Promise((resolve, reject) => {
            this.pending.set(id, { resolve, reject });
            this.ws.send(JSON.stringify({ id, method, params }));
        });
    }
    close() {
        try { this.ws.close(); } catch (_) {}
    }
}

const port = await getFreePort();
const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'toco-cdp-'));
const chrome = spawn(chromePath, [
    '--headless=new',
    '--disable-gpu',
    '--no-first-run',
    '--no-default-browser-check',
    `--remote-debugging-port=${port}`,
    `--user-data-dir=${userDataDir}`,
    'about:blank',
], { stdio: 'ignore' });

try {
    const wsUrl = await waitForDebugger(port);
    const cdp = new CDPClient(wsUrl);
    await cdp.connect();
    await cdp.send('Page.enable');
    await cdp.send('Runtime.enable');

    const loadDone = new Promise(resolve => cdp.on('Page.loadEventFired', resolve));
    await cdp.send('Page.navigate', { url: siteUrl });
    await loadDone;

    // Wait briefly until `dict` & `TocoMotion` are initialized on the page
    for (let i = 0; i < 40; i++) {
        const ready = await cdp.send('Runtime.evaluate', {
            expression: 'typeof dict !== "undefined" && typeof TocoMotion !== "undefined"',
            returnByValue: true,
        });
        if (ready?.result?.value === true) break;
        await new Promise(r => setTimeout(r, 100));
    }

    const scriptSource = fs.readFileSync(scriptFile, 'utf8');
    const allKeys = JSON.parse(fs.readFileSync(keysJsonFile, 'utf8'));
    const allResults = [];
    const batchSize = 14;
    for (let i = 0; i < allKeys.length; i += batchSize) {
        const batch = allKeys.slice(i, i + batchSize);
        const expr = `(${scriptSource})(${JSON.stringify(batch)})`;
        const evalRes = await cdp.send('Runtime.evaluate', {
            expression: expr,
            returnByValue: true,
            awaitPromise: true,
        });
        if (evalRes.exceptionDetails) {
            throw new Error(
                evalRes.exceptionDetails.exception?.description ||
                evalRes.exceptionDetails.text ||
                'JS evaluation failed'
            );
        }
        allResults.push(...evalRes.result.value);
    }
    fs.writeFileSync(outJsonFile, JSON.stringify(allResults));
    cdp.close();
} finally {
    try { chrome.kill(); } catch (_) {}
    await new Promise(r => setTimeout(r, 200));
    try { fs.rmSync(userDataDir, { recursive: true, force: true }); } catch (_) {}
}
