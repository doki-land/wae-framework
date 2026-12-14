// Static server for the browser contract page.
//
// The crate directory is the root, so `/pkg/*` and `/tests/browser/*` resolve the
// same way they do on disk and no build step is involved.
import { createServer } from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const port = Number(process.argv[2] ?? process.env.PORT ?? 8787);

const types = {
    '.html': 'text/html; charset=utf-8',
    '.js': 'text/javascript; charset=utf-8',
    '.mjs': 'text/javascript; charset=utf-8',
    '.json': 'application/json; charset=utf-8',
    '.wasm': 'application/wasm',
};

const server = createServer((request, response) => {
    const url = new URL(request.url ?? '/', 'http://127.0.0.1');
    if (url.pathname === '/') {
        // Redirect so the page's relative imports resolve next to the HTML file.
        response.writeHead(302, { location: '/tests/browser/contract.html' }).end();
        return;
    }
    const relative = decodeURIComponent(url.pathname).replace(/^\/+/, '');
    const file = path.resolve(root, relative);
    if (file !== root && !file.startsWith(`${root}${path.sep}`)) {
        response.writeHead(403, { 'content-type': 'text/plain; charset=utf-8' }).end('outside the crate');
        return;
    }
    fs.readFile(file, (error, data) => {
        if (error) {
            response.writeHead(404, { 'content-type': 'text/plain; charset=utf-8' }).end(`not found: ${relative}`);
            return;
        }
        response.writeHead(200, { 'content-type': types[path.extname(file)] ?? 'application/octet-stream' }).end(data);
    });
});

server.listen(port, '127.0.0.1', () => {
    console.log(`wasm contract page: http://127.0.0.1:${port}/`);
});
