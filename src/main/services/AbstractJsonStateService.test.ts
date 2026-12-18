import assert from 'node:assert/strict';
import nativeFs from 'node:fs';
import files from 'node:fs/promises';
import {mkdtemp, mkdir, rename, rm, writeFile} from 'node:fs/promises';
import {syncBuiltinESMExports} from 'node:module';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {test, type TestContext} from 'node:test';
import AbstractJsonStateService from './AbstractJsonStateService';
import type {SaveError} from '../../common/ipcContract';

class History extends AbstractJsonStateService<{ids: number[]}> {
    constructor(filename: string) {
        super(filename, {ids: []}, raw => raw as {ids: number[]});
    }

    add(id: number) {
        return this.mutate(draft => { draft.ids.push(id); });
    }

    reset() {
        return this.resetToDefaults();
    }
}

async function openHistory(t: TestContext) {
    const directory = await mkdtemp(path.join(tmpdir(), 'ogb-history-'));
    t.after(() => rm(directory, {recursive: true, force: true}));
    const filename = path.join(directory, 'history.json');
    await writeFile(filename, '{"ids":[]}');
    const history = new History(filename);
    await history.get();
    return {history, filename};
}

test('shutdown drains accepted edits, rejects later changes and allows a failed flush to retry', async t => {
    const {history, filename} = await openHistory(t);
    const accepted = history.add(1);
    history.beginShutdown();
    t.mock.method(files, 'rename', async () => { throw new Error('locked'); }, {times: 1});
    await assert.rejects(history.flush(), /locked/);
    assert.deepEqual(await accepted, {ids: [1]});
    await assert.rejects(history.add(2), /shutting down/);
    await assert.rejects(history.reset(), /shutting down/);
    await history.flush();
    await assert.rejects(history.add(3), /shutting down/);
    assert.deepEqual(JSON.parse(await files.readFile(filename, 'utf8')), {ids: [1]});
});

test('edits publish in order and only the latest snapshot reaches disk after a pause', {timeout: 5000}, async t => {
    const {history, filename} = await openHistory(t);
    const started = Promise.withResolvers<void>();
    const writes = t.mock.method(files, 'rename', async (...args: Parameters<typeof rename>) => {
        started.resolve();
        await rename(...args);
    });
    const changes: number[][] = [];
    history.on('changed', data => changes.push(data.ids));
    const ids = [1, 2, 3, 4, 5];
    const results = await Promise.all(ids.map(id => history.add(id)));
    assert.equal(writes.mock.callCount(), 0);
    assert.deepEqual(changes, ids.map(id => ids.slice(0, id)));
    assert.deepEqual(results.map(result => result.ids), changes);
    await started.promise;
    assert.equal(writes.mock.callCount(), 1);
    await history.flush();
    assert.deepEqual(JSON.parse(await files.readFile(filename, 'utf8')), {ids});

    const first = history.add(6);
    const invalid = history.mutate(draft => {
        draft.ids.push(7);
        throw new Error('bad recipe');
    });
    const last = history.add(8);
    await first;
    await assert.rejects(invalid, /bad recipe/);
    await last;
    assert.deepEqual(history.getCached().ids, [...ids, 6, 8]);
    await history.dispose();
    assert.equal(writes.mock.callCount(), 2);
});

test('an overdue save uses a zero delay if another edit arrives before the timer runs', async t => {
    const {history} = await openHistory(t);
    const timers = t.mock.method(globalThis, 'setTimeout');
    const now = t.mock.method(Date, 'now', () => 1000);
    await history.add(1);
    now.mock.mockImplementation(() => 3050);
    await history.add(2);
    assert.equal(timers.mock.calls.at(-1)!.arguments[1], 0);
    await history.dispose();
});

test('continuous edits still trigger a save within two seconds', {timeout: 5000}, async t => {
    const {history, filename} = await openHistory(t);
    t.mock.timers.enable({apis: ['Date', 'setTimeout']});
    const started = Promise.withResolvers<void>();
    const writes = t.mock.method(files, 'rename', async (...args: Parameters<typeof rename>) => {
        started.resolve();
        await rename(...args);
    });
    for (let i = 0; i < 20; i++) {
        await history.add(i);
        t.mock.timers.tick(100);
    }
    await started.promise;
    await history.flush();
    assert.equal(writes.mock.callCount(), 1);
    assert.deepEqual(JSON.parse(await files.readFile(filename, 'utf8')), history.getCached());
});

test('failed change listeners leave committed saves and later listeners intact', async t => {
    const {history, filename} = await openHistory(t);
    const errors = t.mock.method(console, 'error', () => { throw new Error('window closed'); });
    const changes: number[][] = [];
    history.once('changed', () => { throw new Error('sync failure'); });
    history.once('changed', async () => { throw new Error('async failure'); });
    history.on('changed', data => changes.push(data.ids));

    const results = await Promise.all([history.add(1), history.add(2)]);
    assert.equal(results[1], history.getCached());
    await history.flush();
    assert.deepEqual(JSON.parse(await files.readFile(filename, 'utf8')), {ids: [1, 2]});
    await history.reset();
    assert.equal(history.getLoadError(), undefined);
    assert.deepEqual(changes, [[1], [1, 2], []]);
    assert.equal(errors.mock.callCount(), 2);
});

test('logging failures cannot interrupt a save or leave the cache behind the file', async t => {
    const {history, filename} = await openHistory(t);
    t.mock.method(console, 'log', () => { throw new Error('window closed'); });
    const result = await history.add(1);
    assert.deepEqual(result, {ids: [1]});
    assert.equal(history.getCached(), result);
    await history.flush();
    assert.deepEqual(JSON.parse(await files.readFile(filename, 'utf8')), result);
});

test('a slow write does not delay edits and flush waits for the latest snapshot', {timeout: 5000}, async t => {
    const {history, filename} = await openHistory(t);
    const started = Promise.withResolvers<void>();
    const release = Promise.withResolvers<void>();
    const writes = t.mock.method(files, 'rename', async (...args: Parameters<typeof rename>) => {
        started.resolve();
        await release.promise;
        await rename(...args);
    });
    await history.add(1);
    const flushing = history.flush();
    await started.promise;
    await history.add(2);
    await history.mutate({ids: [3]});
    await history.add(4);
    assert.deepEqual(history.getCached().ids, [3, 4]);
    assert.equal(writes.mock.callCount(), 1);
    release.resolve();
    await flushing;
    assert.equal(writes.mock.callCount(), 2);
    assert.deepEqual(JSON.parse(await files.readFile(filename, 'utf8')), {ids: [3, 4]});
});

test('a failed reset preserves the original file and leaves unsaved edits retryable', async t => {
    const {history, filename} = await openHistory(t);
    await history.add(1);
    await history.flush();
    const original = await files.readFile(filename, 'utf8');
    await history.add(2);
    t.mock.method(files, 'rename', async () => { throw new Error('disk full'); }, {times: 2});
    await assert.rejects(history.flush(), /disk full/);
    await assert.rejects(history.reset(), /disk full/);
    assert.equal(await files.readFile(filename, 'utf8'), original);
    assert.deepEqual(history.getCached().ids, [1, 2]);
    assert.equal(history.getLoadError(), undefined);
    assert.match(String(history.getSaveError()), /disk full/);

    await history.flush();
    assert.equal(history.getSaveError(), undefined);
    assert.deepEqual(JSON.parse(await files.readFile(filename, 'utf8')), {ids: [1, 2]});
    await history.reset();
    assert.deepEqual(history.getCached().ids, []);
    assert.deepEqual(JSON.parse(await files.readFile(filename, 'utf8')), {ids: []});
});

test('failed saves retain live edits and the error until a successful write', async t => {
    const {history, filename} = await openHistory(t);
    const errors: (SaveError | undefined)[] = [];
    history.on('saveError', error => errors.push(error));
    t.mock.method(files, 'rename', async () => { throw new Error('write failed'); }, {times: 1});
    await history.add(1);
    await assert.rejects(history.flush(), /write failed/);
    assert.deepEqual(history.getCached().ids, [1]);
    assert.equal(await files.readFile(filename, 'utf8'), '{"ids":[]}');
    await history.add(2);
    assert.match(String(history.getSaveError()), /write failed/);
    assert.equal(errors.length, 1);
    await history.flush();
    assert.deepEqual(errors, ['[history.json] Failed to save: write failed', undefined]);
    assert.deepEqual(JSON.parse(await files.readFile(filename, 'utf8')), {ids: [1, 2]});

    const before = history.add(3);
    const reset = history.reset();
    const after = history.add(4);
    const final = history.add(5);
    assert.deepEqual(await before, {ids: [1, 2, 3]});
    await reset;
    assert.deepEqual(await after, {ids: [4]});
    assert.equal(await final, history.getCached());
    await history.dispose();
    assert.deepEqual(JSON.parse(await files.readFile(filename, 'utf8')), {ids: [4, 5]});
});

test('JSON state watches nonrecursively and follows edits, replacements and recreation', {timeout: 30000}, async t => {
    class State extends AbstractJsonStateService<{value: number}> {
        constructor(filename: string) {
            super(filename, {value: 0}, raw => {
                assert.equal(typeof (raw as {value: unknown}).value, 'number');
                return raw as {value: number};
            });
        }
    }

    const directory = await mkdtemp(path.join(tmpdir(), 'ogb-state-watch-'));
    const filename = path.join(directory, 'config.json');
    await writeFile(filename, '{"value":1}');
    await mkdir(path.join(directory, 'build'));
    await writeFile(path.join(directory, 'build', 'unrelated.json'), '{}');
    const watches: {filename: string; recursive: unknown}[] = [];
    const originalWatch = nativeFs.watch;
    t.mock.method(nativeFs, 'watch', (...args: Parameters<typeof nativeFs.watch>) => {
        const options: unknown = args[1];
        watches.push({
            filename: String(args[0]),
            recursive: typeof options === 'object' && options !== null && 'recursive' in options ? options.recursive : undefined,
        });
        return Reflect.apply(originalWatch, nativeFs, args);
    });
    t.mock.method(nativeFs, 'watchFile', () => {
        throw new Error('JSON state must not poll');
    });
    syncBuiltinESMExports();
    const state = new State(filename);
    t.after(async () => {
        await state.dispose();
        t.mock.restoreAll();
        syncBuiltinESMExports();
        await rm(directory, {recursive: true, force: true});
    });
    assert.deepEqual(await state.get(), {value: 1});
    await state.startExternalWatch();
    assert.deepEqual(watches, [{filename: directory, recursive: false}]);
    let configReads = 0;
    const originalReadFile = files.readFile;
    t.mock.method(files, 'readFile', (...args: Parameters<typeof files.readFile>) => {
        if (String(args[0]) === filename) configReads++;
        return Reflect.apply(originalReadFile, files, args);
    });
    await writeFile(path.join(directory, 'unrelated.json'), '{}');
    await writeFile(path.join(directory, 'build', 'unrelated.json'), '{"changed":true}');
    await new Promise(resolve => setTimeout(resolve, 450));
    assert.equal(configReads, 0, 'Unrelated files must not trigger config reads');
    const updated = (value: number) => new Promise<void>(resolve => {
        const listener = (data: {value: number}) => {
            if (data.value !== value) return;
            state.off('changed', listener);
            resolve();
        };
        state.on('changed', listener);
    });
    const edited = updated(2);
    await writeFile(filename, '{"value":2}');
    await edited;
    const replaced = updated(3);
    const temporary = path.join(directory, 'replacement.json');
    await writeFile(temporary, '{"value":3}');
    await rename(temporary, filename);
    await replaced;
    const deleted = updated(0);
    await rm(filename);
    await deleted;
    const recreated = updated(4);
    await writeFile(filename, '{"value":4}');
    await recreated;
    assert.deepEqual(watches, [{filename: directory, recursive: false}]);
});
