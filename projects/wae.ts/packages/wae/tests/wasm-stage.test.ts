import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { buildCli } from '../src/cli.ts';
import { WaeBuildError } from '../src/build-error.ts';
import { runWasmPack, stageWasmPackage, wasmBuildRequest, wasmPackArgs, type WasmSpawn } from '../src/wasm-stage.ts';

function tempProject(config: string): string {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'wae-wasm-stage-'));
    fs.writeFileSync(path.join(root, 'wae.config.ts'), config);
    return root;
}

function writeFiles(root: string, files: Record<string, string>): void {
    for (const [name, content] of Object.entries(files)) {
        const file = path.join(root, name);
        fs.mkdirSync(path.dirname(file), { recursive: true });
        fs.writeFileSync(file, content);
    }
}

test('`wasmBuildRequest` defaults out-name, out-dir and target', () => {
    const request = wasmBuildRequest('/project', { dir: 'crates/tool-wasm' });
    assert.deepEqual(request, {
        root: '/project',
        dir: 'crates/tool-wasm',
        outName: 'tool-wasm',
        // wasm-pack resolves a relative out-dir against the crate, so the
        // request carries the project-root-resolved path instead.
        outDir: path.resolve('/project', 'crates/tool-wasm', 'pkg'),
        target: 'web',
        release: true,
    });
});

test('`wasmBuildRequest` keeps explicit out-name, out-dir and target', () => {
    const request = wasmBuildRequest('/project', {
        dir: 'rust/wasm',
        outName: 'tool',
        outDir: 'dist/wasm',
        target: 'nodejs',
        stage: 'packages/tool-wasm',
    });
    assert.equal(request.outName, 'tool');
    assert.equal(request.outDir, path.resolve('/project', 'dist/wasm'));
    assert.equal(request.target, 'nodejs');
    // `stage` is a CLI concern, not a wasm-pack argument.
    assert.equal('stage' in request, false);
});

test('`wasmPackArgs` places flags after the crate and drops `--release` when unset', () => {
    const request = wasmBuildRequest('/project', { dir: 'crates/tool', outDir: 'dist', outName: 'tool', target: 'bundler' });
    assert.deepEqual(wasmPackArgs(request), [
        'build',
        'crates/tool',
        '--target',
        'bundler',
        '--out-dir',
        path.resolve('/project', 'dist'),
        '--out-name',
        'tool',
        '--release',
    ]);
    assert.deepEqual(wasmPackArgs({ ...request, release: false }), [
        'build',
        'crates/tool',
        '--target',
        'bundler',
        '--out-dir',
        path.resolve('/project', 'dist'),
        '--out-name',
        'tool',
    ]);
});

test('`runWasmPack` forwards one wasm-pack invocation from the project root', () => {
    const calls: Array<{ command: string; args: readonly string[]; cwd: string; stdio: string }> = [];
    const spawn: WasmSpawn = (command, args, options) => {
        calls.push({ command, args, cwd: options.cwd, stdio: options.stdio });
        return { status: 0 };
    };
    const root = path.resolve(os.tmpdir(), 'wae-wasm-spawn-ok');
    runWasmPack(wasmBuildRequest(root, { dir: 'crates/tool' }), spawn);
    assert.equal(calls.length, 1);
    assert.equal(calls[0].command, 'wasm-pack');
    assert.equal(calls[0].cwd, root);
    assert.equal(calls[0].stdio, 'inherit');
    assert.deepEqual(calls[0].args, wasmPackArgs(wasmBuildRequest(root, { dir: 'crates/tool' })));
});

test('`runWasmPack` maps spawn errors, signals and exit codes to build_step_failed', () => {
    const request = wasmBuildRequest('/project', { dir: 'crates/tool' });
    const cases: Array<[WasmSpawn, RegExp]> = [
        [() => ({ status: null, error: new Error('ENOENT') }), /could not start/],
        [() => ({ status: null, signal: 'SIGKILL' }), /killed by SIGKILL/],
        [() => ({ status: 101 }), /exit 101/],
        [() => ({ status: null }), /exit null/],
    ];
    for (const [spawn, pattern] of cases) {
        assert.throws(
            () => runWasmPack(request, spawn),
            (error: unknown) => error instanceof WaeBuildError
                && error.code === 'build_step_failed'
                && pattern.test(error.message),
        );
    }
});

test('`stageWasmPackage` replaces the staging directory with a recursive copy', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'wae-wasm-copy-'));
    try {
        writeFiles(root, {
            'crates/tool/pkg/tool.js': 'export {};',
            'crates/tool/pkg/tool_bg.wasm': 'wasm-bytes',
            'crates/tool/pkg/snippets/helper.js': 'helper',
            'packages/tool-wasm/stale.js': 'stale',
        });
        const staged = stageWasmPackage(root, 'crates/tool/pkg', 'packages/tool-wasm');
        assert.equal(staged, path.join(root, 'packages', 'tool-wasm'));
        assert.equal(fs.readFileSync(path.join(staged, 'tool.js'), 'utf8'), 'export {};');
        assert.equal(fs.readFileSync(path.join(staged, 'tool_bg.wasm'), 'utf8'), 'wasm-bytes');
        assert.equal(fs.readFileSync(path.join(staged, 'snippets', 'helper.js'), 'utf8'), 'helper');
        // The previous contents are gone: staging is a clean copy, not a merge.
        assert.equal(fs.existsSync(path.join(staged, 'stale.js')), false);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('`stageWasmPackage` creates missing parent directories', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'wae-wasm-mkdir-'));
    try {
        writeFiles(root, { 'pkg/tool.js': 'tool' });
        const staged = stageWasmPackage(root, 'pkg', 'packages/scope/tool-wasm');
        assert.equal(fs.readFileSync(path.join(staged, 'tool.js'), 'utf8'), 'tool');
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('`stageWasmPackage` refuses a missing package, a shared path and unsafe targets', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'wae-wasm-reject-'));
    try {
        writeFiles(root, { 'pkg/tool.js': 'tool', 'pkg/nested/tool.js': 'nested' });
        const cases: Array<[string, string, RegExp, string]> = [
            ['pkg/missing', 'packages/tool-wasm', /package is missing/, 'build_artifact_missing'],
            ['pkg', 'pkg', /equals its source/, 'build_platform_package_invalid'],
            ['pkg', '.', /refusing to stage over the project root/, 'build_platform_package_invalid'],
            ['pkg', path.parse(root).root, /refusing to stage over the project root/, 'build_platform_package_invalid'],
            ['pkg/nested', 'pkg', /contains the WASM source/, 'build_platform_package_invalid'],
        ];
        for (const [from, to, pattern, code] of cases) {
            assert.throws(
                () => stageWasmPackage(root, from, to),
                (error: unknown) => error instanceof WaeBuildError
                    && error.code === code
                    && pattern.test(error.message),
                `${from} -> ${to}`,
            );
        }
        // Rejections happen before deletion: the source still exists.
        assert.equal(fs.existsSync(path.join(root, 'pkg', 'tool.js')), true);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('`wasm build --dry-run` plans the wasm-pack call without running it', async () => {
    const root = tempProject(`
export default defineConfig({
    wasm: {
        dir: 'crates/tool-wasm',
        stage: 'packages/tool-wasm',
    },
});
`);
    try {
        const code = await buildCli().parse(['wasm', 'build', '--project', root, '--dry-run']);
        assert.equal(code, 0);
        assert.equal(fs.existsSync(path.join(root, 'crates', 'tool-wasm', 'pkg')), false);
        assert.equal(fs.existsSync(path.join(root, 'packages', 'tool-wasm')), false);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('`wasm stage --dry-run` plans the copy without touching the staging directory', async () => {
    const root = tempProject(`
export default defineConfig({
    wasm: {
        dir: 'crates/tool-wasm',
        stage: 'packages/tool-wasm',
    },
});
`);
    try {
        writeFiles(root, { 'crates/tool-wasm/pkg/tool.js': 'tool' });
        const code = await buildCli().parse(['wasm', 'stage', '--project', root, '--dry-run']);
        assert.equal(code, 0);
        assert.equal(fs.existsSync(path.join(root, 'packages', 'tool-wasm')), false);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('`wasm stage` copies the built package into the configured directory', async () => {
    const root = tempProject(`
export default defineConfig({
    wasm: {
        dir: 'crates/tool-wasm',
        outDir: 'dist/wasm',
        stage: 'packages/tool-wasm',
    },
});
`);
    try {
        writeFiles(root, { 'dist/wasm/tool_wasm.js': 'glue' });
        const code = await buildCli().parse(['wasm', 'stage', '--project', root]);
        assert.equal(code, 0);
        assert.equal(fs.readFileSync(path.join(root, 'packages', 'tool-wasm', 'tool_wasm.js'), 'utf8'), 'glue');
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('`wasm` commands reject a missing config or staging directory', async () => {
    const root = tempProject(`
export default defineConfig({});
`);
    const withoutStage = tempProject(`
export default defineConfig({
    wasm: { dir: 'crates/tool-wasm' },
});
`);
    try {
        assert.equal(await buildCli().parse(['wasm', 'build', '--project', root, '--dry-run']), 1);
        assert.equal(await buildCli().parse(['wasm', 'stage', '--project', root, '--dry-run']), 1);
        assert.equal(await buildCli().parse(['wasm', 'stage', '--project', withoutStage, '--dry-run']), 1);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
        fs.rmSync(withoutStage, { recursive: true, force: true });
    }
});
