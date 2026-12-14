/**
 * WebAssembly build and staging primitives for `wae wasm`.
 *
 * `wasm-pack` owns the Rust-to-JS glue. This module only resolves the request
 * from `wae.config.ts`, invokes wasm-pack, and copies the generated package to
 * the configured staging directory. Product facades keep their own entry.
 */
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { BUILD_CODES, WaeBuildError } from './build-error.js';
import type { WaeWasmConfig } from './config.js';

/** Resolved wasm-pack invocation for one project. */
export type WasmBuildOptions = {
    /** Project root; wasm-pack runs here. */
    root: string;
    /** Crate directory relative to the project root. */
    dir: string;
    /** `wasm-pack --out-name`. */
    outName: string;
    /**
     * Absolute output directory.
     *
     * wasm-pack resolves a relative `--out-dir` against the crate directory, not
     * the project root, so the request always carries the resolved path.
     */
    outDir: string;
    /** `wasm-pack --target`. */
    target: 'web' | 'nodejs' | 'bundler' | 'deno';
    /** Always build the optimized artifact. */
    release: boolean;
};

/** Resolve one config into the exact wasm-pack request. */
export function wasmBuildRequest(root: string, config: WaeWasmConfig): WasmBuildOptions {
    const outDir = config.outDir ?? path.join(config.dir, 'pkg');
    return {
        root,
        dir: config.dir,
        outName: config.outName ?? path.basename(config.dir),
        outDir: path.resolve(root, outDir),
        target: config.target ?? 'web',
        release: true,
    };
}

/** wasm-pack arguments for one request; exported so tests need no binary. */
export function wasmPackArgs(options: WasmBuildOptions): string[] {
    const args = ['build', options.dir, '--target', options.target, '--out-dir', options.outDir, '--out-name', options.outName];
    if (options.release) args.push('--release');
    return args;
}

/** Spawn signature used by [`runWasmPack`]; injectable for tests. */
export type WasmSpawn = (
    command: string,
    args: readonly string[],
    options: { cwd: string; stdio: 'inherit' },
) => { status?: number | null; signal?: string | null; error?: Error };

/** Run `wasm-pack build` and surface failures as `WaeBuildError`. */
export function runWasmPack(options: WasmBuildOptions, spawn: WasmSpawn = spawnSync as unknown as WasmSpawn): void {
    const args = wasmPackArgs(options);
    const result = spawn('wasm-pack', args, { cwd: path.resolve(options.root), stdio: 'inherit' });
    if (result.error !== undefined) {
        throw new WaeBuildError(
            BUILD_CODES.stepFailed,
            `wasm-pack ${args.join(' ')} could not start in ${options.root}: ${result.error.message}`,
        );
    }
    if (result.signal !== undefined && result.signal !== null) {
        throw new WaeBuildError(
            BUILD_CODES.stepFailed,
            `wasm-pack ${args.join(' ')} was killed by ${result.signal} in ${options.root}`,
        );
    }
    if (result.status !== 0) {
        throw new WaeBuildError(
            BUILD_CODES.stepFailed,
            `wasm-pack ${args.join(' ')} failed in ${options.root} (exit ${String(result.status)})`,
        );
    }
}

/**
 * Replace `toDir` with a copy of the built package.
 *
 * The target must be a dedicated staging directory: the project root, filesystem
 * roots and any directory that contains the source are rejected before deletion.
 */
export function stageWasmPackage(root: string, fromDir: string, toDir: string): string {
    const from = path.resolve(root, fromDir);
    const to = path.resolve(root, toDir);
    if (!fs.existsSync(from)) {
        throw new WaeBuildError(BUILD_CODES.artifactMissing, `the WASM package is missing: ${from}`, { attempts: [from] });
    }
    if (from === to) {
        throw new WaeBuildError(BUILD_CODES.platformPackageInvalid, `the WASM staging directory equals its source: ${to}`);
    }
    const projectRoot = path.resolve(root);
    if (to === projectRoot || to === path.parse(to).root) {
        throw new WaeBuildError(BUILD_CODES.platformPackageInvalid, `refusing to stage over the project root: ${to}`);
    }
    if (`${from}${path.sep}`.startsWith(`${to}${path.sep}`)) {
        throw new WaeBuildError(BUILD_CODES.platformPackageInvalid, `the staging directory contains the WASM source: ${to}`);
    }
    fs.rmSync(to, { recursive: true, force: true });
    fs.mkdirSync(path.dirname(to), { recursive: true });
    fs.cpSync(from, to, { recursive: true });
    if (!fs.existsSync(to)) {
        throw new WaeBuildError(BUILD_CODES.artifactMissing, `the staged WASM package was not written: ${to}`, {
            attempts: [to],
        });
    }
    return to;
}
