import fs from "fs/promises";
import path from "path";
import {watch} from 'node:fs';
import {freeze, produce, type Draft, type PatchListener} from "immer";
import TypedEventEmitter from "../../common/TypedEventEmitter";
import isFileMissingError from "../../common/isFileMissingError";
import {FileHandle} from "node:fs/promises";
import type {SaveError} from '../../common/ipcContract';

class FileChangedError extends Error {}

type JsonStateEvents<TData> = {
    saveError: (error: SaveError | undefined) => void;
    changed: (data: TData, loadError: string | undefined, source: NormalizeSource) => void;
};

type MutationRecipe<TData> = ((draft: Draft<TData>) => void) | TData;
export type NormalizeSource = 'load' | 'mutate';

/**
 * Edits and reloads run in order. Each edit publishes a frozen snapshot immediately,
 * so a slow disk write can finish in the background while later edits are applied.
 */
export abstract class AbstractJsonStateService<TData> extends TypedEventEmitter<JsonStateEvents<TData>> {
    private static readonly EXTERNAL_RELOAD_DEBOUNCE_MS = 200;
    private static readonly SELF_SAVE_SUPPRESS_MS = 1500;

    private commandQueue: Promise<void> = Promise.resolve();
    private closing = false;
    private dirty = false;
    private pendingSince?: number;
    private saveTimer?: NodeJS.Timeout;
    private writing?: Promise<void>;
    private saveError?: SaveError;
    private readonly fileConflict: SaveError;
    private externalWatchStarted = false;
    private stopExternalWatch?: () => void;
    private externalReloadTimer?: NodeJS.Timeout;
    private lastWrittenAtMs = 0;
    private lastKnownFileText?: string;
    protected loadGeneration = 0;
    private loadError?: string;
    private readonly defaultData: TData;
    private data: TData;

    protected constructor(
        protected readonly savePath: string,
        defaultData: TData,
        private readonly parseDataFn: (raw: unknown) => TData,
        private readonly upgradeRawDataFn?: (raw: unknown) => unknown,
    ) {
        super();
        this.fileConflict = {changedFile: path.basename(savePath)};
        this.defaultData = freeze(defaultData, true);
        this.data = this.defaultData;
        void this.enqueue(() => this.loadFromDisk());
    }

    async get() {
        await this.commandQueue;
        return this.data;
    }

    mutate(mutator: MutationRecipe<TData>, onNormalize?: PatchListener): Promise<TData> {
        if (this.closing) return Promise.reject(new Error('OGB is shutting down.'));
        return this.enqueue(() => {
            if (this.loadError) throw new Error(this.loadError);
            const produced = mutator instanceof Function ? produce(this.data, mutator) : mutator;
            const next = this.normalizeData(produced, 'mutate', onNormalize);
            if (next !== this.data) {
                this.dirty = true;
                this.emitChanged(next, 'mutate');
            }
            if (this.dirty) this.scheduleSave();
            return this.data;
        });
    }

    private scheduleSave() {
        const now = Date.now();
        this.pendingSince ??= now;
        clearTimeout(this.saveTimer);
        // Save after a pause, or every two seconds during a continuous slider drag.
        const delay = Math.max(0, Math.min(250, this.pendingSince + 2000 - now));
        this.saveTimer = setTimeout(() => {
            this.saveTimer = undefined;
            void this.enqueue(() => {
                if (!this.saveTimer) this.startSave();
            });
        }, delay);
    }

    private cancelSaveTimer() {
        clearTimeout(this.saveTimer);
        this.saveTimer = undefined;
        this.pendingSince = undefined;
    }

    private startSave() {
        if (!this.dirty || this.writing) return;
        this.cancelSaveTimer();
        this.writing = this.save(this.data);
        // Background failures are reported via saveError. Explicit flushes also reject.
        void this.writing.catch(() => {});
    }

    async flush() {
        while (true) {
            // Start the write in order with resets and reloads, then wait outside the queue.
            const {write} = await this.enqueue(() => {
                this.startSave();
                return {write: this.writing};
            });
            if (!write) return;
            await write;
        }
    }

    private async save(snapshot: TData) {
        try {
            await this.writeDataToDisk(snapshot, {expectedText: this.lastKnownFileText});
            this.dirty = this.data !== snapshot;
            this.setSaveError(undefined);
        } catch (error) {
            const failure = this.logAndError('Failed to save', error);
            this.setSaveError(failure.message, error);
            throw failure;
        } finally {
            this.writing = undefined;
            if (this.pendingSince !== undefined && !this.saveTimer) this.scheduleSave();
        }
    }

    getSaveError() {
        return this.saveError;
    }

    private setSaveError(message: string | undefined, cause?: unknown) {
        const error = cause instanceof FileChangedError ? this.fileConflict : message;
        if (this.saveError === error) return;
        this.saveError = error;
        for (const listener of this.rawListeners('saveError')) {
            void this.notify(() => listener.call(this, error));
        }
    }

    getCached() {
        return this.data;
    }

    getLoadError() {
        return this.loadError;
    }

    async startExternalWatch() {
        await this.commandQueue;
        if (this.closing || this.externalWatchStarted) return;
        const runReload = () => {
            const remainingSuppressMs = AbstractJsonStateService.SELF_SAVE_SUPPRESS_MS - (Date.now() - this.lastWrittenAtMs);
            if (remainingSuppressMs > 0) {
                this.externalReloadTimer = setTimeout(runReload, remainingSuppressMs);
                return;
            }
            this.externalReloadTimer = undefined;
            this.enqueue(() => this.handleExternalChange()).catch(()=>{});
        };

        const scheduleExternalReload = () => {
            if (this.externalReloadTimer) clearTimeout(this.externalReloadTimer);
            this.externalReloadTimer = setTimeout(runReload, AbstractJsonStateService.EXTERNAL_RELOAD_DEBOUNCE_MS);
        };

        // Watch the parent nonrecursively so atomic saves don't leave us watching
        // an obsolete file handle. Unrelated files must not schedule a reload.
        const filename = path.basename(this.savePath);
        const watcher = watch(path.dirname(this.savePath), {recursive: false}, (_event, changed) => {
            // Some platforms omit the filename; conservatively recheck our file.
            if (changed === null || changed === filename) scheduleExternalReload();
        });
        watcher.on('error', error => this.logAndError('Config file watch failed', error));
        this.stopExternalWatch = () => watcher.close();
        this.externalWatchStarted = true;
    }

    private emitChanged(data: TData, source: NormalizeSource, loadError?: string): void {
        this.data = freeze(data, true);
        this.loadError = loadError;
        // Keep once() wrappers and let each listener run even if an earlier one throws.
        for (const listener of this.rawListeners('changed')) {
            void this.notify(() => listener.call(this, this.data, this.loadError, source));
        }
    }

    private async notify(listener: () => void) {
        try {
            await listener();
        } catch (error) {
            this.logAndError('Change listener failed', error);
        }
    }

    // Stop accepting edits before either store begins its final flush. Already
    // queued edits still run, and a failed flush can still be retried.
    beginShutdown() {
        this.closing = true;
        if (this.externalReloadTimer) {
            clearTimeout(this.externalReloadTimer);
            this.externalReloadTimer = undefined;
        }
        this.externalWatchStarted = false;
        this.stopExternalWatch?.();
        this.stopExternalWatch = undefined;
    }

    async dispose(): Promise<void> {
        this.beginShutdown();
        await this.flush();
    }

    protected reloadAfterSaveFailure() {
        if (this.closing) return Promise.reject(new Error('OGB is shutting down.'));
        return this.enqueue(async () => {
            await this.writing?.catch(() => {});
            if (this.saveError) await this.loadFromDisk();
        });
    }

    protected async resetToDefaults() {
        if (this.closing) throw new Error('OGB is shutting down.');
        await this.enqueue(async () => {
            try {
                await this.writing?.catch(() => {});
                this.log(`Resetting`);
                const defaults = this.prepareLoadedData(this.defaultData);
                await this.writeDataToDisk(defaults, 'reset');
                this.publishLoadedData(defaults);
                this.log(`Reset`);
            } catch (error) {
                throw this.logAndError(`Failed to reset`, error);
            }
        });
    }

    private logAndError(msg: string, error?: unknown) {
        let full = `[${path.basename(this.savePath)}] ${msg}`;
        if (error) {
            full += `: ${error instanceof Error ? error.message : String(error)}`;
        }
        this.log(full, true);
        return new Error(full);
    }

    private log(msg: string, isError = false) {
        try {
            if (isError) console.error(msg);
            else console.log(`[${path.basename(this.savePath)}] ${msg}`);
        } catch {
            // Logging forwards to the renderer. A closed window cannot undo a disk write.
        }
    }

    private enqueue<TResult>(command: () => TResult | Promise<TResult>): Promise<TResult> {
        const task = this.commandQueue.then(command);
        this.commandQueue = task.then(() => undefined, () => undefined);
        return task;
    }

    private async handleExternalChange(): Promise<void> {
        // A pending save checks the file immediately before replacing it. Never
        // reload over local edits, even if the watcher fires before the debounce.
        if (this.dirty) {
            if (this.saveError && !this.writing) this.scheduleSave();
            return;
        }
        let rawText: string | undefined;
        try {
            rawText = await fs.readFile(this.savePath, "utf-8");
            // Skip delayed watcher events when the on-disk bytes still match our last durable write.
            if (rawText === this.lastKnownFileText && this.loadError === undefined) {
                return;
            }
        } catch (error) {
            if (!isFileMissingError(error)) {
                await this.loadFromDisk();
                return;
            }
        }
        await this.loadFromDisk(rawText);
    }

    private async loadFromDisk(prefetchedRawText?: string): Promise<void> {
        try {
            this.log(`Loading`);
            const {normalized, sourceText, shouldPersist} = await this.readAndNormalizeData(prefetchedRawText);
            if (shouldPersist) {
                await this.writeDataToDisk(normalized, {expectedText: sourceText});
            } else {
                this.lastKnownFileText = sourceText;
            }
            this.publishLoadedData(normalized);
            this.log(`Loaded`);
        } catch (error) {
            const ex = this.logAndError(`Failed to load`, error);
            if (this.dirty) {
                this.setSaveError(ex.message, error);
                throw ex;
            }
            this.emitChanged(this.data, 'load', ex.message);
            throw ex;
        }
    }

    private publishLoadedData(data: TData) {
        this.loadGeneration++;
        this.cancelSaveTimer();
        this.dirty = false;
        this.setSaveError(undefined);
        this.emitChanged(data, 'load');
    }

    private prepareLoadedData(raw: unknown) {
        const parsed = this.parseDataFn(this.upgradeRawData(raw));
        return this.normalizeData(parsed, 'load');
    }

    private async readAndNormalizeData(prefetchedRawText?: string): Promise<{
        normalized: TData;
        sourceText?: string;
        shouldPersist: boolean;
    }> {
        let sourceText = prefetchedRawText;
        let parsedJson: unknown;
        let loadedFromMissingFile = false;

        if (sourceText !== undefined) {
            parsedJson = JSON.parse(sourceText) as unknown;
        } else {
            try {
                sourceText = await fs.readFile(this.savePath, "utf-8");
                parsedJson = JSON.parse(sourceText) as unknown;
            } catch (error) {
                if (!isFileMissingError(error)) throw error;
                parsedJson = this.defaultData;
                loadedFromMissingFile = true;
            }
        }

        const jsonBeforeUpgrade = JSON.stringify(parsedJson);
        const normalized = this.prepareLoadedData(parsedJson);
        return {
            normalized,
            sourceText,
            shouldPersist: loadedFromMissingFile || jsonBeforeUpgrade !== JSON.stringify(normalized),
        };
    }

    private async writeDataToDisk(
        data: TData,
        mode: {expectedText: string | undefined} | 'reset',
    ): Promise<void> {
        this.log(`Saving`);
        const serialized = JSON.stringify(data, null, 2);
        const saveDir = path.dirname(this.savePath);
        const tempPath = path.join(
            saveDir,
            `.${path.basename(this.savePath)}.${process.pid}.${Date.now()}.tmp`,
        );
        this.lastWrittenAtMs = Date.now(); // This is set before the save on purpose since the watcher could activate any time
        await fs.mkdir(saveDir, {recursive: true});

        let fd: FileHandle | undefined;
        try {
            fd = await fs.open(tempPath, 'w');
            await fd.writeFile(serialized);
            await fd.sync();
            await fd.close();
            fd = undefined;
            // An explicit reset can replace even an unreadable config without rotating upgrade backups.
            if (mode !== 'reset') await this.checkFileAndBackup(data, mode.expectedText);
            await fs.rename(tempPath, this.savePath);
        } catch(e) {
            if (fd) try { await fd.close(); } catch {}
            try { await fs.unlink(tempPath); } catch {}
            throw e;
        }

        this.lastKnownFileText = serialized;
        this.log(`Saved`);
    }

    private async checkFileAndBackup(data: TData, expectedText: string | undefined): Promise<void> {
        const nextVersion = this.getVersionKey(data);
        let currentText: string | undefined;
        try {
            currentText = await fs.readFile(this.savePath, 'utf8');
        } catch (error) {
            if (!isFileMissingError(error)) throw error;
        }
        if (currentText !== expectedText) {
            throw new FileChangedError(`${path.basename(this.savePath)} changed on disk. Restore the original file to save your edits, or reload to discard them.`);
        }
        if (currentText === undefined || nextVersion === undefined) return;
        if (this.getVersionKey(JSON.parse(currentText)) === nextVersion) return;

        const {dir, name, ext} = path.parse(this.savePath);
        const backupPath = path.join(dir, `${name}.bak.1${ext}`);
        const olderBackupPath = path.join(dir, `${name}.bak.2${ext}`);
        try {
            await fs.rename(backupPath, olderBackupPath);
        } catch (error) {
            if (!isFileMissingError(error)) throw error;
        }
        // Copy before replacing the config; a backup failure must abort the upgrade.
        await fs.copyFile(this.savePath, backupPath);
    }

    private normalizeData(data: TData, source: NormalizeSource, onNormalize?: PatchListener): TData {
        return produce(data, draft => this.normalizeDraft(draft, source), onNormalize);
    }

    protected normalizeDraft(_draft: Draft<TData>, _source: NormalizeSource): void {
        // no-op by default
    }

    protected upgradeRawData(raw: unknown): unknown {
        return this.upgradeRawDataFn ? this.upgradeRawDataFn(raw) : raw;
    }

    /** Opt into upgrade backups by identifying the versions persisted by this service. */
    protected getVersionKey(_raw: unknown): string | undefined {
        return undefined;
    }

}

export default AbstractJsonStateService;
