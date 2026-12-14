// Headless browser check for the shared WASM value contract.
//
// Serves the crate directory, loads `contract.html` over HTTP so the glue
// fetches `*_bg.wasm` itself, then polls the page status through the Chrome
// DevTools Protocol. Fails on a missing browser, a load error, or a timeout so
// the CI job cannot pass without actually initializing the module.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const serve = path.join(here, '..', 'serve.mjs');
const timeoutMs = Number(process.env.WAE_BROWSER_TIMEOUT_MS ?? 30_000);

function browserCandidates() {
    const explicit = process.env.CHROME_PATH;
    if (explicit) return [explicit];
    return [
        'google-chrome',
        'google-chrome-stable',
        'chromium',
        'chromium-browser',
        'C:/Program Files/Google/Chrome/Application/chrome.exe',
        'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
    ];
}

function startServer(port) {
    return new Promise((resolve, reject) => {
        const child = spawn(process.execPath, [serve, String(port)], { stdio: ['ignore', 'pipe', 'pipe'] });
        let output = '';
        let settled = false;
        const finish = (error) => {
            if (settled) return;
            settled = true;
            clearTimeout(timer);
            if (error) reject(error);
            else resolve(child);
        };
        const timer = setTimeout(() => finish(new Error(`the static server printed no URL:\n${output}`)), timeoutMs);
        child.stdout.on('data', (chunk) => {
            output += String(chunk);
            if (output.includes('wasm contract page:')) finish();
        });
        child.stderr.on('data', (chunk) => {
            output += String(chunk);
        });
        child.on('error', (error) => finish(error));
        child.on('exit', (code) => finish(new Error(`the static server exited with ${String(code)}:\n${output}`)));
    });
}

async function startServerOnFreePort() {
    const requested = process.env.WAE_BROWSER_PORT;
    const candidates = requested === undefined
        ? [8787, 30000 + Math.floor(Math.random() * 20000)]
        : [Number(requested)];
    let lastError;
    for (const port of candidates) {
        try {
            return { child: await startServer(port), port };
        } catch (error) {
            lastError = error;
        }
    }
    throw lastError;
}

function startChrome(binary) {
    return new Promise((resolve, reject) => {
        const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'wae-chrome-'));
        const child = spawn(
            binary,
            [
                '--headless=new',
                '--no-sandbox',
                '--disable-gpu',
                '--disable-dev-shm-usage',
                `--user-data-dir=${profile}`,
                '--remote-debugging-port=0',
                'about:blank',
            ],
            { stdio: ['ignore', 'ignore', 'pipe'] },
        );
        let output = '';
        let settled = false;
        const finish = (error, value) => {
            if (settled) return;
            settled = true;
            clearTimeout(timer);
            if (error) reject(error);
            else resolve(value);
        };
        const timer = setTimeout(() => finish(new Error(`Chrome printed no DevTools endpoint:\n${output}`)), timeoutMs);
        child.stderr.on('data', (chunk) => {
            output += String(chunk);
            const match = /DevTools listening on (ws:\/\/[^\s]+)/.exec(output);
            if (match) finish(null, { child, endpoint: new URL(match[1]) });
        });
        child.on('error', (error) => finish(error));
        child.on('exit', (code) => finish(new Error(`Chrome exited with ${String(code)}:\n${output}`)));
    });
}

async function openPage(endpoint, url) {
    const http = `http://${endpoint.host}/json/new?${encodeURIComponent(url)}`;
    const response = await fetch(http, { method: 'PUT' });
    assert.equal(response.ok, true, `cannot open ${url}: ${response.status} ${response.statusText}`);
    const target = await response.json();
    assert.equal(typeof target.webSocketDebuggerUrl, 'string', 'the tab has no DevTools socket');
    const socket = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => {
        socket.addEventListener('open', resolve, { once: true });
        socket.addEventListener('error', () => reject(new Error('the DevTools socket failed to open')), { once: true });
    });
    return socket;
}

function evaluate(socket, id, expression) {
    return new Promise((resolve, reject) => {
        const onMessage = (event) => {
            const message = JSON.parse(String(event.data));
            if (message.id !== id) return;
            socket.removeEventListener('message', onMessage);
            if (message.error) {
                reject(new Error(`Runtime.evaluate failed: ${message.error.message}`));
                return;
            }
            resolve(message.result.result.value);
        };
        socket.addEventListener('message', onMessage);
        socket.send(JSON.stringify({ id, method: 'Runtime.evaluate', params: { expression, returnByValue: true } }));
    });
}

const probe = `(() => {
    const status = document.querySelector('#status');
    const detail = document.querySelector('#detail');
    return status ? { state: status.dataset.status ?? 'running', text: status.textContent, detail: detail?.textContent ?? '' } : null;
})()`;

async function waitForContract(socket) {
    const deadline = Date.now() + timeoutMs;
    let last = null;
    for (let id = 1; Date.now() < deadline; id += 1) {
        last = await evaluate(socket, id, probe);
        if (last && last.state === 'ok') return last;
        if (last && last.state === 'error') throw new Error(`the contract page failed: ${last.text}\n${last.detail}`);
        await new Promise((resolve) => setTimeout(resolve, 250));
    }
    throw new Error(`the contract page did not finish in ${timeoutMs} ms: ${JSON.stringify(last)}`);
}

const started = await startServerOnFreePort();
const server = started.child;
const port = started.port;
let chrome;
try {
    let lastError;
    for (const candidate of browserCandidates()) {
        try {
            chrome = await startChrome(candidate);
            break;
        } catch (error) {
            lastError = error;
        }
    }
    assert.ok(chrome, `no Chrome/Chromium is available (${lastError?.message ?? 'no candidate'})`);
    const socket = await openPage(chrome.endpoint, `http://127.0.0.1:${port}/tests/browser/contract.html`);
    try {
        const result = await waitForContract(socket);
        assert.match(result.text, /^wasm value contract ok/, `unexpected status text: ${result.text}`);
        console.log(`browser contract ok (${result.text})`);
    } finally {
        socket.close();
    }
} finally {
    chrome?.child.kill();
    server.kill();
}
