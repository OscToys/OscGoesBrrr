/// <reference types="node" />
import assert from 'node:assert/strict';
import {test} from 'node:test';
import {createServer} from 'vite';
import {applyPatches, enablePatches} from 'immer';

test('the renderer rejects invalid IPC results without losing its last good state', async t => {
    const server = await createServer({
        configFile: false,
        appType: 'custom',
        server: {middlewareMode: true, hmr: false},
        optimizeDeps: {noDiscovery: true},
        ssr: {noExternal: ['react', 'jotai']},
        plugins: [{
            name: 'test-ipc-cache-host',
            enforce: 'pre',
            resolveId(id) {
                if (id === 'react' || id === 'jotai') return '\0cache-test:' + id;
                if (id === '../../ipc' || id === 'test-cache-ipc') return '\0cache-test:ipc';
                return undefined;
            },
            load(id) {
                if (id === '\0cache-test:react') return `
                    export const effects = [];
                    export const state = [];
                    export const useCallback = fn => fn;
                    export const useRef = current => ({current});
                    export const useEffect = effect => effects.push(effect);
                    export const useState = initial => {
                        const index = state.push(initial) - 1;
                        return [initial, next => { state[index] = next; }];
                    };
                `;
                if (id === '\0cache-test:jotai') return `
                    import {createStore} from 'jotai/vanilla';
                    export {atom} from 'jotai/vanilla';
                    export const store = createStore();
                    export const useStore = () => store;
                `;
                if (id === '\0cache-test:ipc') return `
                    export const listeners = new Map();
                    export const requests = [];
                    export const edits = [];
                    export const invokeIpc = async (channel, edit) => {
                        requests.push(channel);
                        if (channel === 'config:edit') {
                            const result = Promise.withResolvers();
                            edits.push({edit, ...result});
                            return result.promise;
                        }
                    };
                    export const onIpc = (channel, listener) => {
                        listeners.set(channel, listener);
                        return () => listeners.delete(channel);
                    };
                `;
                return undefined;
            },
        }],
    });
    t.after(() => server.close());
    const {useConfig} = await server.ssrLoadModule('/src/frontend/components/settings/useIpcBackedCache.ts');
    const {effects, state} = await server.ssrLoadModule('react');
    const {store} = await server.ssrLoadModule('jotai');
    const ipc = await server.ssrLoadModule('test-cache-ipc');
    const {parseConfigResult, parseSettingsStateResult} = await server.ssrLoadModule('/src/frontend/settingsValidation.ts');
    const incomplete = {ok: true, data: {outputs: []}};
    assert.throws(() => parseConfigResult({ok: false, error: 42}));
    assert.throws(() => parseSettingsStateResult({ok: true, error: 'missing data'}));
    assert.throws(() => parseSettingsStateResult(incomplete), /intifaceConnected/);
    assert.throws(() => parseSettingsStateResult(incomplete), /vrchat/);
    const cache = useConfig();
    const dispose = effects[0]();
    assert.deepEqual(ipc['requests'], ['storage:request', 'config:request']);
    const storage = ipc['listeners'].get('storage:changed');
    const receive = ipc['listeners'].get('config:changed');
    const config = {
        version: 5,
        outputs: [{
            id: 'device',
            plugin: 'future',
            extra: true,
            links: [{plugin: 'future', kind: 'unknown', level: -3, options: {keep: true}}],
        }],
        plugins: {future: {version: 1, opaque: true}},
    };
    const initial = {generation: 1, config};
    receive({ok: true, data: initial});
    assert.deepEqual(store.get(cache.dataAtom), config);
    receive({ok: true, data: {...initial, config: {...config, version: 'invalid'}}});
    assert.match(String(state[0]), /version/);
    assert.deepEqual(store.get(cache.dataAtom), config);
    receive({ok: false, error: 'Config validation failed'});
    assert.equal(state[0], 'Config validation failed');
    assert.deepEqual(store.get(cache.dataAtom), config);
    receive({ok: true, data: initial});
    assert.equal(state[0], undefined);

    await t.test('edit replies reconcile without config broadcasts or snapshot requests', async () => {
        enablePatches();
        const edits = ipc['edits'];
        let committed = initial;
        const toggle = (key: string) => {
            const current = store.get(cache.dataAtom);
            const future = {...current.plugins.future, [key]: true};
            store.set(cache.dataAtom, {...current, plugins: {...current.plugins, future}});
        };
        const complete = async (index: number) => {
            const {edit, resolve} = edits[index];
            assert.equal(edit.generation, committed.generation);
            committed = {
                generation: committed.generation,
                config: applyPatches(committed.config, edit.patches),
            };
            resolve({ok: true});
            await new Promise(resolve => setImmediate(resolve));
        };
        toggle('a');
        toggle('b');
        storage('disk full', 'history locked');
        receive({ok: true, data: initial});
        assert.equal(store.get(cache.dataAtom).plugins.future.b, true);
        assert.equal(edits.length, 2);
        await complete(0);
        assert.equal(store.get(cache.dataAtom).plugins.future.b, true);
        toggle('c');
        await complete(1);
        await complete(2);
        assert.equal(state[2], 'disk full');
        assert.equal(state[3], 'history locked');
        storage(undefined, 'history locked');
        assert.equal(state[2], undefined);
        assert.equal(state[3], 'history locked');
        storage(undefined, undefined);
        assert.deepEqual(committed.config.plugins.future, {
            ...config.plugins.future,
            a: true,
            b: true,
            c: true,
        });
        assert.deepEqual(edits[2].edit.patches, [{op: 'add', path: ['plugins', 'future', 'c'], value: true}]);
        assert.deepEqual(store.get(cache.dataAtom), committed.config);

        toggle('d');
        toggle('e');
        edits[3].resolve({ok: false, error: 'write failed', snapshot: committed});
        await complete(4);
        assert.equal(state[1], 'write failed');
        assert.equal(store.get(cache.dataAtom).plugins.future.d, undefined);
        assert.equal(store.get(cache.dataAtom).plugins.future.e, true);

        toggle('f');
        assert.equal(state[1], 'write failed');
        edits[5].resolve({ok: false, error: 'write failed', snapshot: committed});
        await new Promise(resolve => setImmediate(resolve));
        assert.equal(state[1], 'write failed');
        toggle('g');
        assert.equal(state[1], 'write failed');
        await complete(6);
        assert.equal(state[1], undefined);

        toggle('h');
        toggle('i');
        edits[8].resolve({ok: true});
        await new Promise(resolve => setImmediate(resolve));
        edits[7].resolve({
            ok: true,
            corrections: [{op: 'remove', path: ['plugins', 'future', 'h']}],
        });
        await new Promise(resolve => setImmediate(resolve));
        assert.equal(store.get(cache.dataAtom).plugins.future.h, undefined);
        assert.equal(store.get(cache.dataAtom).plugins.future.i, true);

        toggle('j');
        toggle('k');
        edits[10].resolve({ok: true});
        await new Promise(resolve => setImmediate(resolve));
        edits[9].resolve({ok: false, error: 'write failed', snapshot: committed});
        await new Promise(resolve => setImmediate(resolve));
        assert.equal(store.get(cache.dataAtom).plugins.future.j, undefined);
        assert.equal(store.get(cache.dataAtom).plugins.future.k, true);

        assert.equal(state[1], 'write failed');
        toggle('l');
        const external = {...config, outputs: []};
        receive({ok: true, data: {generation: 2, config: external}});
        assert.equal(state[1], undefined);
        assert.deepEqual(store.get(cache.dataAtom), external);
        edits[11].resolve({ok: false, error: 'Settings changed', snapshot: committed});
        await new Promise(resolve => setImmediate(resolve));
        assert.equal(state[1], undefined);
        receive({ok: true, data: initial});
        assert.deepEqual(store.get(cache.dataAtom), external);

        toggle('m');
        toggle('n');
        // A rejection can deliver the reset snapshot before the change event.
        edits[12].resolve({ok: false, error: 'Settings changed', snapshot: {generation: 3, config}});
        await new Promise(resolve => setImmediate(resolve));
        assert.equal(state[1], undefined);
        assert.deepEqual(store.get(cache.dataAtom), config);
        toggle('o');
        edits[14].resolve({ok: false, error: 'New error', snapshot: {generation: 3, config}});
        await new Promise(resolve => setImmediate(resolve));
        assert.equal(state[1], 'New error');
        edits[13].reject(new Error('Late reply'));
        await new Promise(resolve => setImmediate(resolve));
        assert.equal(state[1], 'New error');
        toggle('p');
        edits[15].resolve({ok: false, error: 'Settings changed', snapshot: initial});
        await new Promise(resolve => setImmediate(resolve));
        assert.deepEqual(state[1], {key: 'settingsChanged'});
        assert.equal(edits.length, 16);
        assert.equal(ipc['requests'].filter((channel: string) => channel === 'config:request').length, 1);
    });
    dispose();
    assert.equal(ipc['listeners'].size, 0);
});
