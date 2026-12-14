/**
 * `wae wasm smoke`: verify a built wasm-pack package and run the product smoke.
 *
 * wasm-pack derives the file names from `--out-name`; WAE checks that the
 * delivery is complete (glue, bindings, declarations, package metadata) and that
 * the wasm section is a real module. The product-level assertions stay in the
 * consumer: `wasm.smoke` names an ES module that WAE runs with the resolved
 * package directory in `WAE_WASM_PACKAGE`.
 */
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { BUILD_CODES, WaeBuildError } from './build-error.js';

/** One verified file in the built package. */
export type WasmArtifactFile = { name: string; bytes: number };

/** What a wasm-pack output directory must contain for one out-name. */
export type WasmPackageReport = { dir: string; outName: string; files: WasmArtifactFile[] };

/** Files every wasm-pack target writes for `outName`. */
export function wasmArtifactNames(outName: string): string[] {
    return ['package.json', `${outName}.js`, `${outName}.d.ts`, `${outName}_bg.wasm`];
}

/** Environment variable carrying the package directory to the product smoke. */
export const WASM_PACKAGE_ENV = 'WAE_WASM_PACKAGE';

/**
 * Verify a built package: every expected file exists, the package metadata is
 * JSON, and the wasm payload starts with the `\0asm` header at version 1.
 *
 * A missing file means the build did not deliver what the config declared; a
 * malformed wasm section means the artifact cannot be initialized by any host.
 */
export function inspectWasmPackage(dir: string, outName: string): WasmPackageReport {
    const names = wasmArtifactNames(outName);
    const missing = names.filter((name) => !fs.existsSync(path.join(dir, name)));
    if (missing.length > 0) {
        throw new WaeBuildError(
            BUILD_CODES.artifactMissing,
            `the WASM package is incomplete in ${dir}: missing ${missing.join(', ')}`,
            { attempts: missing.map((name) => path.join(dir, name)) },
        );
    }

    const metadata = path.join(dir, 'package.json');
    try {
        JSON.parse(fs.readFileSync(metadata, 'utf8'));
    } catch (error) {
        throw new WaeBuildError(BUILD_CODES.platformPackageInvalid, `invalid WASM package metadata: ${metadata}`, {
            attempts: [metadata],
            cause: error,
        });
    }

    const wasm = path.join(dir, `${outName}_bg.wasm`);
    const header = fs.readFileSync(wasm).subarray(0, 8);
    if (header.length < 8 || header.readUInt32LE(0) !== 0x6d736100 || header.readUInt32LE(4) !== 1) {
        throw new WaeBuildError(BUILD_CODES.platformPackageInvalid, `not a WebAssembly module: ${wasm}`, {
            attempts: [wasm],
        });
    }

    return {
        dir,
        outName,
        files: names.map((name) => ({ name, bytes: fs.statSync(path.join(dir, name)).size })),
    };
}

/** Spawn signature used by [`runWasmSmoke`]; injectable for tests. */
export type WasmSmokeSpawn = (
    command: string,
    args: readonly string[],
    options: { cwd: string; env: NodeJS.ProcessEnv; stdio: 'inherit' },
) => { status?: number | null; signal?: string | null; error?: Error };

/** Run the product smoke module declared by `wasm.smoke`. */
export function runWasmSmoke(
    root: string,
    report: WasmPackageReport,
    script: string,
    spawn: WasmSmokeSpawn = spawnSync as unknown as WasmSmokeSpawn,
): void {
    const scriptPath = path.resolve(root, script);
    if (!fs.existsSync(scriptPath)) {
        throw new WaeBuildError(BUILD_CODES.artifactMissing, `the WASM smoke script is missing: ${scriptPath}`, {
            attempts: [scriptPath],
        });
    }
    const env = { ...process.env, [WASM_PACKAGE_ENV]: report.dir };
    const result = spawn(process.execPath, [scriptPath], { cwd: path.resolve(root), env, stdio: 'inherit' });
    if (result.error !== undefined) {
        throw new WaeBuildError(
            BUILD_CODES.stepFailed,
            `the WASM smoke could not start in ${root}: ${result.error.message}`,
            { cause: result.error },
        );
    }
    if (result.signal !== undefined && result.signal !== null) {
        throw new WaeBuildError(BUILD_CODES.stepFailed, `the WASM smoke (${script}) was killed by ${result.signal}`);
    }
    if (result.status !== 0) {
        throw new WaeBuildError(
            BUILD_CODES.stepFailed,
            `the WASM smoke (${script}) failed (exit ${String(result.status)})`,
        );
    }
}
