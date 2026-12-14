/**
 * `wae build` orchestration: native → types → ts → ui → skills → wasm → staging.
 *
 * Every configured step must produce the artifact it declared. A missing target,
 * artifact, platform package, or release-set mismatch fails with a stable code
 * instead of being skipped.
 */
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { BUILD_CODES, WaeBuildError } from './build-error.js';
import { DEFAULT_NATIVE_TYPES_OUT, parseMetadata, renderNativeModule, type NativeMetadata } from './native-types.js';
import {
    loadConfig,
    parseStaticObject,
    WAE_CONFIG_FILE,
    type WaeBuildStepName,
    type WaeConfig,
    type WaeNativeTarget,
    type WaePlatformPackage,
    type WaeSkillsPackage,
} from './config.js';
import { cargoBuildNative, findNativeArtifact, nativeBuildRequest, selectNativeTarget, stageBuiltArtifact } from './native-stage.js';
import { auditSkills } from './skills-audit.js';
import { inspectWasmPackage, runWasmSmoke } from './wasm-smoke.js';
import { runWasmPack, stageWasmPackage, wasmBuildRequest } from './wasm-stage.js';
import { resolveWindowPolicy, windowModeSupport } from './window.js';

/** Exact `X.Y.Z` versions, no ranges or prerelease. */
export const EXACT_VERSION_RE = /^\d+\.\d+\.\d+$/;

export type BuildStepStatus = 'ok' | 'skipped' | 'planned';

export type BuildStepReport = {
    name: WaeBuildStepName | 'default';
    status: BuildStepStatus;
    detail: string;
};

export type BuildReport = {
    root: string;
    source: 'file' | 'default';
    configPath?: string;
    dryRun: boolean;
    steps: BuildStepReport[];
};

export type BuildOptions = {
    /** Directory where config discovery starts. */
    startDir: string;
    /** Overrides `native.crate` only; never replaces the config file. */
    packageOverride?: string;
    /** Overrides the selected native target only. */
    targetOverride?: string;
    dryRun?: boolean;
    log?: (line: string) => void;
};

type BuildContext = {
    root: string;
    config: WaeConfig;
    dryRun: boolean;
    packageOverride?: string;
    log: (line: string) => void;
};

type StepResult = { step: BuildStepReport; selected?: WaeNativeTarget };

/** Run the canonical build and return a per-step report. */
export async function runBuild(options: BuildOptions): Promise<BuildReport> {
    const log = options.log ?? ((line: string) => console.log(line));
    const loaded = loadConfig(options.startDir);
    const dryRun = Boolean(options.dryRun);
    const report: BuildReport = {
        root: loaded.root,
        source: loaded.source,
        ...(loaded.path === undefined ? {} : { configPath: loaded.path }),
        dryRun,
        steps: [],
    };

    if (loaded.config === undefined) {
        const step = runDefaultBuild(loaded.root, {
            dryRun,
            packageOverride: options.packageOverride,
            log,
        });
        report.steps.push(step);
        return report;
    }

    log(`[build] config: ${loaded.path ?? '<default>'}`);
    const context: BuildContext = {
        root: loaded.root,
        config: loaded.config,
        dryRun,
        ...(options.packageOverride === undefined ? {} : { packageOverride: options.packageOverride }),
        log,
    };

    const declared = context.config.build?.steps?.map((step) => step.name);
    const runs = (name: WaeBuildStepName): boolean => declared === undefined || declared.includes(name);
    if (declared !== undefined) log(`[build] steps: ${declared.join(' → ')} (narrowed by \`build.steps\`)`);

    const native = runs('native') ? await runStep('native', () => runNativeStep(context, options.targetOverride), log) : undefined;
    const selected = native?.selected;
    if (native !== undefined) report.steps.push(native.step);
    if (runs('types')) report.steps.push((await runStep('types', () => runTypesStep(context, selected), log)).step);
    if (runs('ts')) report.steps.push((await runStep('ts', () => runTsStep(context), log)).step);
    if (runs('ui')) report.steps.push((await runStep('ui', () => runUiStep(context), log)).step);
    if (runs('skills')) report.steps.push((await runStep('skills', () => runSkillsStep(context), log)).step);
    if (runs('wasm')) report.steps.push((await runStep('wasm', () => runWasmStep(context), log)).step);
    if (runs('staging')) {
        report.steps.push((await runStep('staging', () => runStagingStep(context, selected), log)).step);
    }
    log(`[build] ok (${dryRun ? 'dry run' : 'built'} ${report.steps.length} step(s))`);
    return report;
}

async function runStep(name: WaeBuildStepName, body: () => StepResult | Promise<StepResult>, log: (line: string) => void): Promise<StepResult> {
    const result = await body();
    const prefix = result.step.status === 'skipped' ? 'skipped — ' : '';
    log(`[build] ${name}: ${prefix}${result.step.detail}`);
    return result;
}

function runNativeStep(context: BuildContext, targetOverride: string | undefined): StepResult {
    const native = context.config.native;
    const crate = context.packageOverride ?? native?.crate;

    if (native === undefined) {
        if (context.packageOverride === undefined) {
            if (context.config.packages !== undefined) {
                throw new WaeBuildError(
                    BUILD_CODES.targetMissing,
                    `\`packages\` declares platform packages but \`native\` has no target to build them from`,
                    { attempts: context.config.packages.map((pkg) => pkg.name) },
                );
            }
            return { step: { name: 'native', status: 'skipped', detail: '`native` is not configured' } };
        }
        if (context.dryRun) {
            return { step: { name: 'native', status: 'planned', detail: `would build crate \`${crate}\`` } };
        }
        cargoBuildNative({ root: context.root, crate: crate! });
        const artifact = findNativeArtifact({ root: context.root, crate: crate! });
        return { step: { name: 'native', status: 'ok', detail: `built \`${crate}\` → ${artifact}` } };
    }

    const selected = selectNativeTarget(native, targetOverride);
    if (context.dryRun) {
        return {
            step: {
                name: 'native',
                status: 'planned',
                detail: `would ${native.stageOnly ? 'stage' : 'build'} \`${crate}\` for \`${selected.platform}-${selected.arch}\` → ${path.join(selected.dir, selected.nodeFile)}`,
            },
            selected,
        };
    }

    const request = nativeBuildRequest(context.root, native, selected);
    if (native.stageOnly !== true) {
        cargoBuildNative(request);
    }
    const artifact = findNativeArtifact(request);
    const destDir = path.resolve(context.root, selected.dir);
    if (!fs.existsSync(destDir)) {
        throw new WaeBuildError(
            BUILD_CODES.platformPackageInvalid,
            `platform package directory is missing: ${destDir}`,
            { platform: `${selected.platform}-${selected.arch}`, attempts: [destDir] },
        );
    }
    const dest = stageBuiltArtifact(artifact, destDir, selected.nodeFile);
    return {
        step: { name: 'native', status: 'ok', detail: `staged \`${selected.platform}-${selected.arch}\` → ${dest}` },
        selected,
    };
}

/**
 * Render the single generated native module from the staged addon.
 *
 * The addon's `__waeTypes` export is the only input besides the declared
 * targets, so the generated file is platform independent and CI can diff it.
 */
function runTypesStep(context: BuildContext, selected: WaeNativeTarget | undefined): StepResult {
    const types = context.config.build?.types;
    if (types === undefined) {
        return { step: { name: 'types', status: 'skipped', detail: '`build.types` is not configured' } };
    }
    const relativeOut = types.out ?? DEFAULT_NATIVE_TYPES_OUT;
    if (context.dryRun) {
        return {
            step: {
                name: 'types',
                status: 'planned',
                detail: `would generate \`${types.package}/${relativeOut}\` from \`__waeTypes\``,
            },
        };
    }
    if (selected === undefined) {
        throw new WaeBuildError(
            BUILD_CODES.targetMissing,
            '`build.types` needs a staged addon; run the `native` step (or declare it in `build.steps`)',
            { attempts: ['native', 'types'] },
        );
    }
    const addonPath = path.resolve(context.root, selected.dir, selected.nodeFile);
    if (!fs.existsSync(addonPath)) {
        throw new WaeBuildError(BUILD_CODES.artifactMissing, `the staged addon is missing: ${addonPath}`, {
            attempts: [addonPath],
        });
    }
    const dir = findPackageDir(context.root, types.package);
    if (dir === undefined) {
        throw new WaeBuildError(
            BUILD_CODES.targetMissing,
            `package \`${types.package}\` listed in \`build.types\` was not found under ${context.root}`,
            { attempts: [types.package] },
        );
    }
    const out = path.resolve(dir, relativeOut);
    const relative = path.relative(dir, out);
    if (relative === '' || path.isAbsolute(relative) || relative.split(path.sep)[0] === '..') {
        throw new WaeBuildError(
            BUILD_CODES.stepFailed,
            `generated native module must stay inside \`${types.package}\`: ${out}`,
            { attempts: [out, dir] },
        );
    }

    let metadata: NativeMetadata;
    try {
        const addon = createRequire(import.meta.url)(addonPath) as { __waeTypes?: unknown };
        metadata = parseMetadata(addon.__waeTypes);
    }
    catch (error) {
        throw new WaeBuildError(
            BUILD_CODES.artifactMissing,
            `cannot read \`__waeTypes\` from the staged addon ${addonPath}: ${error instanceof Error ? error.message : String(error)}`,
            { attempts: [addonPath], cause: error },
        );
    }
    const targets = (context.config.native?.targets ?? []).map((target) => ({
        platform: target.platform,
        arch: target.arch,
        package: target.package,
    }));
    const text = renderNativeModule(metadata, targets);
    fs.mkdirSync(path.dirname(out), { recursive: true });
    fs.writeFileSync(out, text, 'utf8');
    return {
        step: {
            name: 'types',
            status: 'ok',
            detail: `generated ${path.relative(context.root, out)} (${metadata.exports.length} export(s), ${metadata.types.length} type(s))`,
        },
    };
}

function runTsStep(context: BuildContext): StepResult {
    const ts = context.config.build?.ts;
    if (ts === undefined) {
        return { step: { name: 'ts', status: 'skipped', detail: '`build.ts` is not configured' } };
    }
    if (context.dryRun) {
        return {
            step: { name: 'ts', status: 'planned', detail: `would build ${ts.packages.map((name) => `\`${name}\``).join(', ')}` },
        };
    }
    for (const name of ts.packages) {
        const dir = findPackageDir(context.root, name);
        if (dir === undefined) {
            throw new WaeBuildError(
                BUILD_CODES.targetMissing,
                `package \`${name}\` listed in \`build.ts.packages\` was not found under ${context.root}`,
                { attempts: [name] },
            );
        }
        runPnpm(context.root, ['--filter', name, 'run', 'build']);
        assertPackageOutput(dir, name);
    }
    return { step: { name: 'ts', status: 'ok', detail: `built ${ts.packages.join(', ')}` } };
}

function runUiStep(context: BuildContext): StepResult {
    const ui = context.config.build?.ui;
    if (ui === undefined) {
        return { step: { name: 'ui', status: 'skipped', detail: '`build.ui` is not configured' } };
    }
    if (context.dryRun) {
        return { step: { name: 'ui', status: 'planned', detail: `would build \`${ui.package}\`` } };
    }
    const dir = findPackageDir(context.root, ui.package);
    if (dir === undefined) {
        throw new WaeBuildError(
            BUILD_CODES.targetMissing,
            `UI package \`${ui.package}\` listed in \`build.ui\` was not found under ${context.root}`,
            { attempts: [ui.package] },
        );
    }
    runPnpm(context.root, ['--filter', ui.package, 'run', 'build']);

    const stage = context.config.build?.stage ?? [];
    const sources = stage.map((entry) => path.resolve(context.root, entry.from));
    const missing = sources.filter((source) => !fs.existsSync(source));
    if (missing.length) {
        throw new WaeBuildError(
            BUILD_CODES.artifactMissing,
            `the UI build did not produce its declared stage source(s): ${missing.join(', ')}`,
            { attempts: missing },
        );
    }
    return { step: { name: 'ui', status: 'ok', detail: `built \`${ui.package}\`` } };
}

async function runSkillsStep(context: BuildContext): Promise<StepResult> {
    const skills = context.config.skills;
    if (skills === undefined) {
        return { step: { name: 'skills', status: 'skipped', detail: '`skills` is not configured' } };
    }
    if (context.dryRun) {
        return {
            step: {
                name: 'skills',
                status: 'planned',
                detail: `would audit ${skills.packages.length} skill package(s)`,
            },
        };
    }
    let skillsCount = 0;
    for (const pkg of skills.packages) {
        const result = await auditSkills(context.root, pkg, (line) => context.log(`[build] skills: ${line}`));
        skillsCount += result.skills;
    }
    return { step: { name: 'skills', status: 'ok', detail: `${skillsCount} skill(s) across ${skills.packages.length} package(s)` } };
}

/**
 * Refuse a staging target whose resolved path leaves the project root.
 *
 * The config check rejects absolute and `..` strings, but a symlink or junction inside the
 * project can still resolve outside it. `clean` deletes recursively, so the real path has to be
 * checked before anything is removed or written. Missing targets are checked through their
 * nearest existing ancestor, which is also where a new directory would be created.
 */
function assertStagingTarget(root: string, to: string): void {
    let realRoot: string;
    try {
        realRoot = fs.realpathSync(root);
    } catch (error) {
        throw new WaeBuildError(BUILD_CODES.stepFailed, `project root could not be resolved: ${root}`, {
            attempts: [root],
            cause: error,
        });
    }
    let existing = to;
    while (!fs.existsSync(existing)) {
        const parent = path.dirname(existing);
        if (parent === existing) break;
        existing = parent;
    }
    let realExisting: string;
    try {
        realExisting = fs.realpathSync(existing);
    } catch (error) {
        throw new WaeBuildError(BUILD_CODES.stepFailed, `staging target could not be resolved: ${to}`, {
            attempts: [to],
            cause: error,
        });
    }
    if (realExisting === realRoot) {
        if (fs.existsSync(to)) {
            throw new WaeBuildError(
                BUILD_CODES.stepFailed,
                `staging target ${to} resolves to the project root itself, which must not be cleaned`,
                { attempts: [to, realRoot] },
            );
        }
        return;
    }
    const relative = path.relative(realRoot, realExisting);
    if (path.isAbsolute(relative) || relative.split(path.sep)[0] === '..') {
        throw new WaeBuildError(
            BUILD_CODES.stepFailed,
            `staging target ${to} resolves to ${realExisting}, outside the project root ${realRoot}`,
            { attempts: [to, realExisting] },
        );
    }
}

/**
 * Build the browser package, verify it, then stage and smoke it.
 *
 * The step only runs when `wasm` is configured: products that ship Node only
 * stay untouched. Every failure keeps its `WaeBuildError` code so CI can tell a
 * missing toolchain from a broken artifact.
 */
function runWasmStep(context: BuildContext): StepResult {
    const wasm = context.config.wasm;
    if (wasm === undefined) {
        return { step: { name: 'wasm', status: 'skipped', detail: 'no `wasm` block in wae.config.ts' } };
    }
    const request = wasmBuildRequest(context.root, wasm);
    const out = path.resolve(context.root, request.outDir);
    if (context.dryRun) {
        return { step: { name: 'wasm', status: 'planned', detail: `${request.dir} → ${out}` } };
    }
    runWasmPack(request);
    const report = inspectWasmPackage(out, request.outName);
    const details = [`${request.dir} → ${out}`];
    if (wasm.stage !== undefined) {
        details.push(`staged → ${stageWasmPackage(context.root, request.outDir, wasm.stage)}`);
    }
    if (wasm.smoke !== undefined) {
        runWasmSmoke(context.root, report, wasm.smoke);
        details.push(`smoke ${wasm.smoke}`);
    }
    return { step: { name: 'wasm', status: 'ok', detail: details.join(', ') } };
}

function runStagingStep(context: BuildContext, selected: WaeNativeTarget | undefined): StepResult {
    const build = context.config.build;
    const stage = build?.stage ?? [];

    if (context.dryRun) {
        return {
            step: {
                name: 'staging',
                status: 'planned',
                detail: `would apply ${stage.length} stage cop(ies) and validate ${platformPackages(context).length} platform package(s)`,
            },
            selected,
        };
    }

    let copies = 0;
    for (const entry of stage) {
        const from = path.resolve(context.root, entry.from);
        if (!fs.existsSync(from)) {
            throw new WaeBuildError(
                BUILD_CODES.artifactMissing,
                `stage source is missing: ${from}`,
                { attempts: [from] },
            );
        }
        const to = path.resolve(context.root, entry.to);
        assertStagingTarget(context.root, to);
        if (entry.clean) fs.rmSync(to, { recursive: true, force: true });
        copyTree(from, to, entry.ignore ?? []);
        if (!fs.existsSync(to)) {
            throw new WaeBuildError(BUILD_CODES.artifactMissing, `stage target was not written: ${to}`, {
                attempts: [to],
            });
        }
        copies += 1;
    }

    validatePlatformPackages(context, selected);
    validateReleaseSet(context);

    for (const output of build?.outputs ?? []) {
        const file = path.resolve(context.root, output);
        if (!fs.existsSync(file)) {
            throw new WaeBuildError(BUILD_CODES.artifactMissing, `declared build output is missing: ${file}`, {
                attempts: [file],
            });
        }
    }

    const ci = validateCiContract(context);
    const windowPolicy = validateWindowContract(context);
    const runtime = writeRuntimeContract(context);

    const detail = [
        `${copies} stage cop(ies)`,
        `${platformPackages(context).length} platform package(s)`,
        context.config.release === undefined ? 'release not configured' : `release set ${context.config.release.packages.length} package(s)`,
        ci ?? 'ci not configured',
        windowPolicy,
        runtime === undefined ? 'runtime contract not configured' : `runtime contract ${path.relative(context.root, runtime)}`,
    ].join(', ');
    return { step: { name: 'staging', status: 'ok', detail: `validated ${detail}` }, selected };
}

/**
 * Validate the declared CI contract against the files that actually exist.
 *
 * `ci.repo` must match the project manifest, every `ci.workflows` entry must be a
 * real workflow file, `ci.requiredJobs` must be job ids in one of those files,
 * and `shaBinding` may only be claimed when a workflow binds `GITHUB_SHA`.
 */
function validateCiContract(context: BuildContext): string | undefined {
    const ci = context.config.ci;
    if (ci === undefined) return undefined;

    const workflowDir = path.join(context.root, '.github', 'workflows');
    const files = ci.workflows.map((name) => path.join(workflowDir, name));
    const missing = files.filter((file) => !fs.existsSync(file));
    if (missing.length) {
        throw new WaeBuildError(
            BUILD_CODES.ciMismatch,
            `ci contract names workflow(s) that do not exist: ${missing.join(', ')}`,
            { attempts: missing },
        );
    }

    const texts = files.map((file) => fs.readFileSync(file, 'utf8'));
    const jobs = new Set<string>();
    for (const text of texts) for (const id of workflowJobIds(text)) jobs.add(id);
    const missingJobs = (ci.requiredJobs ?? []).filter((job) => !jobs.has(job));
    if (missingJobs.length) {
        throw new WaeBuildError(
            BUILD_CODES.ciMismatch,
            `ci contract requires job(s) no declared workflow defines: ${missingJobs.join(', ')}`,
            { attempts: [...files, ...missingJobs] },
        );
    }

    if (ci.shaBinding === true && !texts.some((text) => text.includes('GITHUB_SHA'))) {
        throw new WaeBuildError(
            BUILD_CODES.ciMismatch,
            '`ci.shaBinding` is on but no declared workflow references `GITHUB_SHA`',
            { attempts: files },
        );
    }

    const repository = projectRepository(context.root);
    if (repository === undefined) {
        throw new WaeBuildError(
            BUILD_CODES.ciMismatch,
            `\`ci.repo\` names \`${ci.repo}\` but the project declares no repository`,
            { attempts: [path.join(context.root, 'package.json'), path.join(context.root, 'Cargo.toml')] },
        );
    }
    if (!repository.toLowerCase().includes(`github.com/${ci.repo}`.toLowerCase())) {
        throw new WaeBuildError(
            BUILD_CODES.ciMismatch,
            `\`ci.repo\` names \`${ci.repo}\` but the project declares \`${repository}\``,
            { attempts: [repository] },
        );
    }

    const covered = [
        `${ci.workflows.length} workflow(s)`,
        `${ci.requiredJobs?.length ?? 0} required job(s)`,
        ci.shaBinding === true ? 'sha binding' : 'no sha binding',
    ];
    return `ci ${ci.repo} (${covered.join(', ')})`;
}

/**
 * Enforce the declared window model against the host capability table.
 *
 * A mode the host cannot honour fails the build with `window_mode_unsupported`
 * and a reason. Returning `false` from a capability probe and continuing with
 * one window would be a silent downgrade, which this contract forbids.
 */
function validateWindowContract(context: BuildContext): string {
    const declared = context.config.window;
    if (declared === undefined) return 'window policy not declared (defaults to single)';

    const policy = resolveWindowPolicy(declared);
    const support = windowModeSupport(policy.mode);
    if (!support.supported) {
        throw new WaeBuildError(
            BUILD_CODES.windowModeUnsupported,
            `\`window.mode\` is \`${policy.mode}\` but the host cannot honour it: ${support.reason ?? 'no reason recorded'}`,
            {
                reason: support.code ?? 'window_mode_unsupported',
                attempts: [`window.mode: '${policy.mode}'`],
            },
        );
    }
    return `window ${policy.mode}${policy.mode === 'single' ? ` (second launch: ${policy.secondLaunch})` : ''}`;
}

/** Job ids declared at the first level of a workflow `jobs:` block. */
function workflowJobIds(text: string): string[] {
    const ids: string[] = [];
    let inJobs = false;
    for (const line of text.split(/\r?\n/)) {
        if (/^jobs:\s*$/.test(line)) {
            inJobs = true;
            continue;
        }
        if (!inJobs) continue;
        if (/^[^\s#]/.test(line)) {
            inJobs = false;
            continue;
        }
        const match = /^ {2}([A-Za-z0-9_-]+):\s*$/.exec(line);
        if (match?.[1] !== undefined) ids.push(match[1]);
    }
    return ids;
}

/** Repository URL from the root `package.json` or the Cargo workspace manifest. */
function projectRepository(root: string): string | undefined {
    const manifestPath = path.join(root, 'package.json');
    if (fs.existsSync(manifestPath)) {
        try {
            const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8')) as Record<string, unknown>;
            const repository = manifest.repository;
            if (typeof repository === 'string' && repository.trim()) return repository;
            if (typeof repository === 'object' && repository !== null && !Array.isArray(repository)) {
                const url = (repository as Record<string, unknown>).url;
                if (typeof url === 'string' && url.trim()) return url;
            }
        } catch {
            // A malformed root manifest is not the CI contract's concern here.
        }
    }
    const cargoPath = path.join(root, 'Cargo.toml');
    if (fs.existsSync(cargoPath)) {
        const match = /^repository\s*=\s*"([^"]+)"/m.exec(fs.readFileSync(cargoPath, 'utf8'));
        if (match?.[1] !== undefined) return match[1];
    }
    return undefined;
}

/**
 * Write the build-time half of `install` / `audit` into the app CLI package.
 *
 * The CLI reads `dist/wae-runtime.json` next to its own entry, so a scaffolded
 * app behaves as configured without importing `wae.config.ts` at runtime.
 */
function writeRuntimeContract(context: BuildContext): string | undefined {
    const install = context.config.install;
    const audit = context.config.audit;
    const window = context.config.window;
    if (install === undefined && audit === undefined && window === undefined) return undefined;

    const packageDir = appCliPackageDir(context);
    if (packageDir === undefined) {
        throw new WaeBuildError(
            BUILD_CODES.targetMissing,
            '`install`, `audit` or `window` needs an app CLI package: declare `skills.packages[].cliEntry` or a `build.ts` package with a `bin` entry',
            { attempts: ['skills.packages[].cliEntry', 'build.ts.packages'] },
        );
    }

    const outDir = path.join(packageDir, 'dist');
    fs.mkdirSync(outDir, { recursive: true });
    const file = path.join(outDir, 'wae-runtime.json');
    const contract = {
        schema: 'wae.runtime/v0',
        ...(install === undefined ? {} : { install: { shortcutDefault: install.shortcutDefault } }),
        ...(audit === undefined ? {} : { audit: { actor: audit.actor } }),
        ...(window === undefined
            ? {}
            : { window: { policy: resolveWindowPolicy(window), host: windowModeSupport(window.mode) } }),
    };
    fs.writeFileSync(file, `${JSON.stringify(contract, null, 2)}\n`);
    return file;
}

/** Locate the package that ships the app CLI entry. */
function appCliPackageDir(context: BuildContext): string | undefined {
    for (const pkg of context.config.skills?.packages ?? []) {
        if (pkg.cliEntry === undefined) continue;
        const dir = path.dirname(path.dirname(path.resolve(context.root, pkg.cliEntry)));
        if (fs.existsSync(path.join(dir, 'package.json'))) return dir;
    }
    for (const name of context.config.build?.ts?.packages ?? []) {
        const dir = findPackageDir(context.root, name);
        if (dir === undefined) continue;
        try {
            const manifest = JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8')) as Record<string, unknown>;
            if (manifest.bin !== undefined) return dir;
        } catch {
            continue;
        }
    }
    return undefined;
}

function platformPackages(context: BuildContext): WaePlatformPackage[] {
    if (context.config.packages !== undefined) return context.config.packages;
    if (context.config.native === undefined) return [];
    return context.config.native.targets.map((target) => ({
        name: target.package,
        dir: target.dir,
        os: [target.platform],
        cpu: [target.arch],
        main: target.nodeFile,
    }));
}

function validatePlatformPackages(context: BuildContext, selected: WaeNativeTarget | undefined): void {
    const selectedKey = selected === undefined ? undefined : `${selected.platform}-${selected.arch}`;
    const native = context.config.native;
    for (const pkg of platformPackages(context)) {
        const dir = path.resolve(context.root, pkg.dir);
        const manifestPath = path.join(dir, 'package.json');
        const target = native?.targets.find((entry) => entry.package === pkg.name);
        const platform = target === undefined ? `${pkg.os.join(',')}-${pkg.cpu.join(',')}` : `${target.platform}-${target.arch}`;
        const invalid = (message: string): never => {
            throw new WaeBuildError(BUILD_CODES.platformPackageInvalid, message, {
                platform,
                attempts: [manifestPath],
            });
        };

        if (!fs.existsSync(manifestPath)) invalid(`platform package manifest is missing: ${manifestPath}`);
        const manifest = readJson(manifestPath, invalid);
        if (manifest.name !== pkg.name) invalid(`platform package name is \`${String(manifest.name)}\`, expected \`${pkg.name}\``);
        if (typeof manifest.version !== 'string' || !EXACT_VERSION_RE.test(manifest.version)) {
            invalid(`platform package \`${pkg.name}\` needs an exact X.Y.Z version, got \`${String(manifest.version)}\``);
        }
        if (!sameStringSet(manifest.os, pkg.os)) {
            invalid(`platform package \`${pkg.name}\` declares os ${format(manifest.os)} but config declares ${format(pkg.os)}`);
        }
        if (!sameStringSet(manifest.cpu, pkg.cpu)) {
            invalid(`platform package \`${pkg.name}\` declares cpu ${format(manifest.cpu)} but config declares ${format(pkg.cpu)}`);
        }
        if (manifest.main !== pkg.main) {
            invalid(`platform package \`${pkg.name}\` declares main \`${String(manifest.main)}\`, expected \`${pkg.main}\``);
        }
        const rawFiles: unknown = manifest.files;
        const files = Array.isArray(rawFiles) ? rawFiles : invalid(`platform package \`${pkg.name}\` must declare a \`files\` array`);
        if (files.length === 0 || !files.includes(pkg.main)) {
            invalid(`platform package \`${pkg.name}\` must list \`${pkg.main}\` in \`files\``);
        }
        for (const entry of files) {
            if (typeof entry !== 'string' || (entry !== pkg.main && !/^(?:readme|license|package)(?:\.(?:md|markdown|txt|json))?$/i.test(entry))) {
                invalid(`platform package \`${pkg.name}\` may only ship the addon and package metadata, found \`${String(entry)}\``);
            }
        }

        if (context.dryRun || selectedKey === undefined || target === undefined) continue;
        if (`${target.platform}-${target.arch}` !== selectedKey) continue;
        const artifact = path.join(dir, pkg.main);
        if (!fs.existsSync(artifact)) {
            throw new WaeBuildError(
                BUILD_CODES.artifactMissing,
                `platform package \`${pkg.name}\` is missing its staged artifact \`${pkg.main}\``,
                { platform: selectedKey, attempts: [artifact] },
            );
        }
    }
}

function validateReleaseSet(context: BuildContext): void {
    const release = context.config.release;
    if (release === undefined) return;
    try {
        new RegExp(release.tagPattern);
    } catch {
        mismatch(`\`release.tagPattern\` is not a valid regular expression: \`${release.tagPattern}\``);
    }

    const entries: { name: string; version: string; dir: string }[] = [];
    const names = new Set<string>();
    for (const entry of release.packages) {
        const dir = path.resolve(context.root, entry.dir);
        const manifestPath = path.join(dir, 'package.json');
        if (!fs.existsSync(manifestPath)) {
            mismatch(`release package manifest is missing: ${manifestPath}`, manifestPath);
        }
        const manifest = readJson(manifestPath, (message, attempts) => mismatch(message, attempts?.[0] ?? manifestPath));
        const name = typeof manifest.name === 'string' ? manifest.name : '';
        if (!name) mismatch(`release package \`${entry.dir}\` has no name`);
        if (entry.name !== undefined && entry.name !== name) {
            mismatch(`release entry \`${entry.name}\` points at package \`${name}\``);
        }
        if (manifest.private === true) mismatch(`release package \`${name}\` is private and cannot be published`);
        if (typeof manifest.version !== 'string' || !EXACT_VERSION_RE.test(manifest.version)) {
            mismatch(`release package \`${name}\` needs an exact X.Y.Z version, got \`${String(manifest.version)}\``);
        }
        if (names.has(name)) mismatch(`release set lists \`${name}\` more than once`);
        names.add(name);
        entries.push({ name, version: manifest.version, dir });
    }

    const versions = new Set(entries.map((entry) => entry.version));
    if (versions.size > 1) {
        mismatch(`release set versions differ: ${entries.map((entry) => `${entry.name}@${entry.version}`).join(', ')}`);
    }

    const expected = publishablePackages(context);
    for (const name of expected) {
        if (!names.has(name)) mismatch(`release set is missing publishable package \`${name}\``);
    }
    for (const name of names) {
        if (!expected.has(name)) mismatch(`release set contains \`${name}\` which is not a publishable package in this project`);
    }

    const platformNames = new Set((context.config.native?.targets ?? []).map((target) => target.package));
    let sawAppPackage = false;
    for (const entry of entries) {
        if (platformNames.has(entry.name)) {
            if (sawAppPackage) mismatch(`platform package \`${entry.name}\` must be listed before app packages`);
            continue;
        }
        sawAppPackage = true;
    }

    const nifty = readNiftyPublishSet(context.root);
    if (nifty !== undefined) {
        for (const name of nifty) {
            if (!names.has(name)) mismatch(`\`nifty.config.ts#publish.packages\` lists \`${name}\`, which is not in \`wae.config.ts#release.packages\``);
        }
        for (const name of names) {
            if (!nifty.has(name)) mismatch(`\`wae.config.ts#release.packages\` lists \`${name}\`, which is not in \`nifty.config.ts#publish.packages\``);
        }
    }

    const cargoPath = path.join(context.root, 'Cargo.toml');
    if (fs.existsSync(cargoPath)) {
        const cargoVersion = readWorkspaceVersion(cargoPath);
        const version = entries[0]?.version;
        if (cargoVersion !== undefined && version !== undefined && cargoVersion !== version) {
            mismatch(`Cargo [workspace.package] version ${cargoVersion} does not match npm release version ${version}`);
        }
    }
}

function publishablePackages(context: BuildContext): Set<string> {
    const expected = new Set<string>();
    for (const pkg of platformPackages(context)) {
        const manifest = tryReadManifest(path.resolve(context.root, pkg.dir));
        if (manifest !== undefined && manifest.private !== true) expected.add(pkg.name);
    }
    for (const name of context.config.build?.ts?.packages ?? []) {
        const dir = findPackageDir(context.root, name);
        const manifest = dir === undefined ? undefined : tryReadManifest(dir);
        if (manifest !== undefined && manifest.private !== true) expected.add(name);
    }
    const ui = context.config.build?.ui?.package;
    if (ui !== undefined) {
        const dir = findPackageDir(context.root, ui);
        const manifest = dir === undefined ? undefined : tryReadManifest(dir);
        if (manifest !== undefined && manifest.private !== true) expected.add(ui);
    }
    return expected;
}

/** Read `publish.packages` from `nifty.config.ts`; `undefined` when absent or not declared. */
function readNiftyPublishSet(root: string): Set<string> | undefined {
    const file = path.join(root, 'nifty.config.ts');
    if (!fs.existsSync(file)) return undefined;
    let parsed: Record<string, unknown>;
    try {
        parsed = parseStaticObject(fs.readFileSync(file, 'utf8'), file);
    } catch (error) {
        mismatch(`cannot parse \`nifty.config.ts\`: ${error instanceof Error ? error.message : String(error)}`);
    }
    const publish = parsed.publish;
    if (!isRecord(publish) || !Array.isArray(publish.packages)) return undefined;
    const names = new Set<string>();
    for (const entry of publish.packages) {
        if (typeof entry === 'string') names.add(entry);
        else if (isRecord(entry) && typeof entry.name === 'string') names.add(entry.name);
    }
    return names.size === 0 ? undefined : names;
}

function runDefaultBuild(
    root: string,
    options: { dryRun: boolean; packageOverride?: string; log: (line: string) => void },
): BuildStepReport {
    const manifest = tryReadManifest(root);
    if (options.packageOverride !== undefined) {
        if (options.dryRun) {
            return { name: 'default', status: 'planned', detail: `would build crate \`${options.packageOverride}\`` };
        }
        cargoBuildNative({ root, crate: options.packageOverride });
        const artifact = findNativeArtifact({ root, crate: options.packageOverride });
        return { name: 'default', status: 'ok', detail: `built \`${options.packageOverride}\` → ${artifact}` };
    }
    if (fs.existsSync(path.join(root, 'pnpm-workspace.yaml'))) {
        if (options.dryRun) {
            return { name: 'default', status: 'planned', detail: 'would build every workspace package' };
        }
        runPnpm(root, ['-r', '--filter', '!.', 'run', 'build']);
        return { name: 'default', status: 'ok', detail: 'built workspace packages' };
    }
    const script = manifest?.scripts;
    const build = isRecord(script) && typeof script.build === 'string' ? script.build : undefined;
    if (build !== undefined && !/\bwae\s+build\b/.test(build)) {
        if (options.dryRun) {
            return { name: 'default', status: 'planned', detail: `would run \`pnpm run build\` (${build})` };
        }
        runPnpm(root, ['run', 'build']);
        const main = typeof manifest?.main === 'string' ? manifest.main : undefined;
        if (main !== undefined && !fs.existsSync(path.resolve(root, main))) {
            throw new WaeBuildError(BUILD_CODES.artifactMissing, `\`pnpm run build\` did not produce \`${main}\``, {
                attempts: [path.resolve(root, main)],
            });
        }
        return { name: 'default', status: 'ok', detail: 'ran the root `build` script' };
    }
    throw new WaeBuildError(
        BUILD_CODES.targetMissing,
        `no ${WAE_CONFIG_FILE} and no default build target under ${root}; add a config or pass \`--package\``,
        { attempts: [path.join(root, WAE_CONFIG_FILE), path.join(root, 'pnpm-workspace.yaml')] },
    );
}

function findPackageDir(root: string, name: string): string | undefined {
    const skip = new Set(['node_modules', '.git', 'target', 'dist', 'build', 'coverage', '.turbo', '.pnpm-store']);
    const walk = (dir: string, depth: number): string | undefined => {
        if (depth > 6) return undefined;
        const manifest = path.join(dir, 'package.json');
        if (fs.existsSync(manifest)) {
            try {
                const parsed = JSON.parse(fs.readFileSync(manifest, 'utf8')) as Record<string, unknown>;
                if (parsed.name === name) return dir;
            } catch {
                // Keep walking: a malformed nested manifest must not hide the real package.
            }
        }
        for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
            if (!entry.isDirectory() || entry.name.startsWith('.') || skip.has(entry.name)) continue;
            const found = walk(path.join(dir, entry.name), depth + 1);
            if (found !== undefined) return found;
        }
        return undefined;
    };
    return walk(path.resolve(root), 0);
}

function assertPackageOutput(dir: string, name: string): void {
    const manifest = tryReadManifest(dir);
    const output = manifest === undefined ? undefined : firstString(manifest.main, moduleEntry(manifest.exports));
    if (output === undefined) {
        throw new WaeBuildError(BUILD_CODES.artifactMissing, `package \`${name}\` declares no \`main\` or export entry`, {
            attempts: [dir],
        });
    }
    const file = path.resolve(dir, output);
    if (!fs.existsSync(file)) {
        throw new WaeBuildError(BUILD_CODES.artifactMissing, `package \`${name}\` build did not produce \`${output}\``, {
            attempts: [file],
        });
    }
}

function moduleEntry(value: unknown): string | undefined {
    if (!isRecord(value)) return undefined;
    const root = value['.'];
    if (typeof root === 'string') return root;
    if (isRecord(root)) return firstString(root.types, root.default, root.import, root.require);
    return undefined;
}

function firstString(...values: unknown[]): string | undefined {
    for (const value of values) {
        if (typeof value === 'string' && value) return value;
    }
    return undefined;
}

function runPnpm(root: string, args: string[]): void {
    // Windows resolves `pnpm` through a `.cmd` shim, which needs a shell. Pass a
    // single command string so Node never concatenates an argument array.
    const command = process.platform === 'win32' ? ['pnpm', ...args.map(shellQuote)].join(' ') : 'pnpm';
    const result = process.platform === 'win32'
        ? spawnSync(command, { cwd: root, stdio: 'inherit', shell: true })
        : spawnSync(command, args, { cwd: root, stdio: 'inherit' });
    if (result.status !== 0) {
        throw new WaeBuildError(
            BUILD_CODES.stepFailed,
            `pnpm ${args.join(' ')} failed in ${root} (exit ${result.status ?? 'null'})`,
        );
    }
}

function shellQuote(value: string): string {
    return /^[A-Za-z0-9@/:._-]+$/.test(value) ? value : `"${value.replace(/"/g, '\\"')}"`;
}

function copyTree(from: string, to: string, ignore: string[]): void {
    const ignored = new Set(ignore);
    fs.cpSync(from, to, {
        recursive: true,
        force: true,
        filter: (source) => !ignored.has(path.basename(source)),
    });
}

function readJson(file: string, fail: (message: string, attempts?: string[]) => never): Record<string, unknown> {
    try {
        return JSON.parse(fs.readFileSync(file, 'utf8')) as Record<string, unknown>;
    } catch (error) {
        fail(`cannot read ${file}: ${error instanceof Error ? error.message : String(error)}`, [file]);
    }
}

function tryReadManifest(dir: string): Record<string, unknown> | undefined {
    const file = path.join(dir, 'package.json');
    if (!fs.existsSync(file)) return undefined;
    try {
        return JSON.parse(fs.readFileSync(file, 'utf8')) as Record<string, unknown>;
    } catch {
        return undefined;
    }
}

function format(value: unknown): string {
    return Array.isArray(value) ? value.map(String).join(',') : '<missing>';
}

function sameStringSet(value: unknown, expected: string[]): boolean {
    if (!Array.isArray(value)) return false;
    const actual = value.map(String).sort();
    const wanted = [...expected].sort();
    return actual.length === wanted.length && actual.every((entry, index) => entry === wanted[index]);
}

function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function mismatch(message: string, attempt?: string): never {
    throw new WaeBuildError(BUILD_CODES.releaseSetMismatch, message, attempt === undefined ? {} : { attempts: [attempt] });
}

/** Read `version` from the `[workspace.package]` table of a Cargo workspace file. */
export function readWorkspaceVersion(cargoPath: string): string | undefined {
    let text: string;
    try {
        text = fs.readFileSync(cargoPath, 'utf8');
    } catch {
        return undefined;
    }
    let inWorkspacePackage = false;
    for (const raw of text.split(/\r?\n/)) {
        const line = raw.replace(/#.*$/, '').trim();
        if (line.startsWith('[')) {
            inWorkspacePackage = line === '[workspace.package]';
            continue;
        }
        if (!inWorkspacePackage) continue;
        const match = line.match(/^version\s*=\s*"([^"]+)"/);
        if (match) return match[1];
    }
    return undefined;
}
