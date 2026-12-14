import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { buildCli } from '../src/cli.ts';
import { WaeBuildError } from '../src/build-error.ts';
import {
    inspectWasmPackage,
    runWasmSmoke,
    wasmArtifactNames,
    WASM_PACKAGE_ENV,
    type WasmSmokeSpawn,
} from '../src/wasm-smoke.ts';

const WASM_HEADER = Buffer.from([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]);

function tempProject(config: string): string {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'wae-wasm-smoke-'));
    fs.writeFileSync(path.join(root, 'wae.config.ts'), config);
    return root;
}

function writePackage(dir: string, outName: string, overrides: Record<string, string | Buffer> = {}): void {
    const files: Record<string, string | Buffer> = {
        'package.json': JSON.stringify({ name: outName, main: `${outName}.js`, types: `${outName}.d.ts` }),
        [`${outName}.js`]: 'export default async function init() {}',
        [`${outName}.d.ts`]: 'export default function init(): Promise<void>;',
        [`${outName}_bg.wasm`]: WASM_HEADER,
        ...overrides,
    };
    fs.mkdirSync(dir, { recursive: true });
    for (const [name, content] of Object.entries(files)) fs.writeFileSync(path.join(dir, name), content);
}

test('`wasmArtifactNames` covers glue, declarations, metadata and the module', () => {
    assert.deepEqual(wasmArtifactNames('tool_wasm'), [
        'package.json',
        'tool_wasm.js',
        'tool_wasm.d.ts',
        'tool_wasm_bg.wasm',
    ]);
});

test('`inspectWasmPackage` reports every expected file with its size', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'wae-wasm-inspect-'));
    try {
        writePackage(root, 'tool_wasm');
        const report = inspectWasmPackage(root, 'tool_wasm');
        assert.equal(report.dir, root);
        assert.equal(report.outName, 'tool_wasm');
        assert.deepEqual(report.files.map((file) => file.name), wasmArtifactNames('tool_wasm'));
        const wasm = report.files.find((file) => file.name === 'tool_wasm_bg.wasm');
        assert.equal(wasm?.bytes, WASM_HEADER.length);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('`inspectWasmPackage` lists the missing files of an incomplete package', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'wae-wasm-missing-'));
    try {
        writePackage(root, 'tool_wasm');
        fs.rmSync(path.join(root, 'tool_wasm.d.ts'));
        assert.throws(
            () => inspectWasmPackage(root, 'tool_wasm'),
            (error: unknown) => error instanceof WaeBuildError
                && error.code === 'build_artifact_missing'
                && /missing tool_wasm\.d\.ts/.test(error.message)
                && error.attempts?.length === 1,
        );
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('`inspectWasmPackage` rejects broken metadata and a non-wasm payload', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'wae-wasm-invalid-'));
    try {
        writePackage(root, 'tool_wasm', { 'package.json': '{"name":' });
        assert.throws(
            () => inspectWasmPackage(root, 'tool_wasm'),
            (error: unknown) => error instanceof WaeBuildError
                && error.code === 'build_platform_package_invalid'
                && /invalid WASM package metadata/.test(error.message),
        );

        writePackage(root, 'tool_wasm', { 'tool_wasm_bg.wasm': Buffer.from('<html>') });
        assert.throws(
            () => inspectWasmPackage(root, 'tool_wasm'),
            (error: unknown) => error instanceof WaeBuildError
                && error.code === 'build_platform_package_invalid'
                && /not a WebAssembly module/.test(error.message),
        );

        writePackage(root, 'tool_wasm', { 'tool_wasm_bg.wasm': Buffer.from([0x00, 0x61, 0x73, 0x6d, 0x02, 0x00, 0x00, 0x00]) });
        assert.throws(() => inspectWasmPackage(root, 'tool_wasm'), /not a WebAssembly module/);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('`runWasmSmoke` hands the package directory to the script through the environment', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'wae-wasm-run-'));
    try {
        fs.writeFileSync(path.join(root, 'smoke.mjs'), 'void 0;\n');
        const calls: Array<{ command: string; args: readonly string[]; cwd: string; env: NodeJS.ProcessEnv }> = [];
        const spawn: WasmSmokeSpawn = (command, args, options) => {
            calls.push({ command, args, cwd: options.cwd, env: options.env });
            return { status: 0 };
        };
        const report = { dir: path.join(root, 'pkg'), outName: 'tool', files: [] };
        runWasmSmoke(root, report, 'smoke.mjs', spawn);
        assert.equal(calls.length, 1);
        assert.equal(calls[0].args[0], path.join(root, 'smoke.mjs'));
        assert.equal(calls[0].cwd, root);
        assert.equal(calls[0].env[WASM_PACKAGE_ENV], report.dir);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('`runWasmSmoke` reports a missing script, spawn errors, signals and exit codes', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'wae-wasm-run-fail-'));
    try {
        const report = { dir: path.join(root, 'pkg'), outName: 'tool', files: [] };
        assert.throws(
            () => runWasmSmoke(root, report, 'missing.mjs', () => ({ status: 0 })),
            (error: unknown) => error instanceof WaeBuildError
                && error.code === 'build_artifact_missing'
                && /smoke script is missing/.test(error.message),
        );

        fs.writeFileSync(path.join(root, 'smoke.mjs'), 'void 0;\n');
        const cases: Array<[WasmSmokeSpawn, RegExp]> = [
            [() => ({ status: null, error: new Error('EACCES') }), /could not start/],
            [() => ({ status: null, signal: 'SIGTERM' }), /killed by SIGTERM/],
            [() => ({ status: 3 }), /exit 3/],
        ];
        for (const [spawn, pattern] of cases) {
            assert.throws(
                () => runWasmSmoke(root, report, 'smoke.mjs', spawn),
                (error: unknown) => error instanceof WaeBuildError
                    && error.code === 'build_step_failed'
                    && pattern.test(error.message),
            );
        }
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('`wasm smoke` verifies the package and runs the configured script', async () => {
    const root = tempProject(`
export default defineConfig({
    wasm: {
        dir: 'crates/tool-wasm',
        outName: 'tool_wasm',
        outDir: 'dist/wasm',
        smoke: 'tests/wasm-smoke.mjs',
    },
});
`);
    const marker = path.join(root, 'smoke-ran');
    try {
        writePackage(path.join(root, 'dist', 'wasm'), 'tool_wasm');
        fs.mkdirSync(path.join(root, 'tests'), { recursive: true });
        fs.writeFileSync(
            path.join(root, 'tests', 'wasm-smoke.mjs'),
            [
                "import assert from 'node:assert/strict';",
                "import fs from 'node:fs';",
                "import path from 'node:path';",
                `assert.ok(process.env.${WASM_PACKAGE_ENV});`,
                `assert.ok(fs.existsSync(path.join(process.env.${WASM_PACKAGE_ENV}, 'tool_wasm_bg.wasm')));`,
                `fs.writeFileSync(${JSON.stringify(marker)}, 'ran');`,
                '',
            ].join('\n'),
        );
        const code = await buildCli().parse(['wasm', 'smoke', '--project', root]);
        assert.equal(code, 0);
        assert.equal(fs.readFileSync(marker, 'utf8'), 'ran');
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('`wasm smoke` fails when the product script fails', async () => {
    const root = tempProject(`
export default defineConfig({
    wasm: {
        dir: 'crates/tool-wasm',
        outName: 'tool_wasm',
        outDir: 'dist/wasm',
        smoke: 'tests/failing.mjs',
    },
});
`);
    try {
        writePackage(path.join(root, 'dist', 'wasm'), 'tool_wasm');
        fs.mkdirSync(path.join(root, 'tests'), { recursive: true });
        fs.writeFileSync(path.join(root, 'tests', 'failing.mjs'), 'process.exit(3);\n');
        assert.equal(await buildCli().parse(['wasm', 'smoke', '--project', root]), 1);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('`wasm smoke` without a script only verifies the delivery', async () => {
    const root = tempProject(`
export default defineConfig({
    wasm: { dir: 'crates/tool-wasm', outName: 'tool_wasm', outDir: 'dist/wasm' },
});
`);
    try {
        writePackage(path.join(root, 'dist', 'wasm'), 'tool_wasm');
        assert.equal(await buildCli().parse(['wasm', 'smoke', '--project', root]), 0);
        fs.rmSync(path.join(root, 'dist', 'wasm', 'package.json'));
        assert.equal(await buildCli().parse(['wasm', 'smoke', '--project', root]), 1);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('`wasm smoke --dry-run` plans without reading the package', async () => {
    const root = tempProject(`
export default defineConfig({
    wasm: { dir: 'crates/tool-wasm', outName: 'tool_wasm', outDir: 'dist/wasm', smoke: 'tests/wasm-smoke.mjs' },
});
`);
    try {
        assert.equal(await buildCli().parse(['wasm', 'smoke', '--project', root, '--dry-run']), 0);
        assert.equal(fs.existsSync(path.join(root, 'dist', 'wasm')), false);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});
