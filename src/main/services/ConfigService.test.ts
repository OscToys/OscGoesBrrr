import 'reflect-metadata';
import assert from 'node:assert/strict';
import {test} from 'node:test';
import fs, {mkdir, mkdtemp, readFile, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {createServer} from 'vite';
import type * as Configuration from '../../common/application/configuration';
import {
    configEditResultSchema,
    configPatches,
    type ConfigEdit,
    type ConfigSnapshot,
} from '../../common/application/configEdits';
import type {Config} from '../../common/application/configTypes';
import {getDefaultLinks} from '../../plugins/vrchat/shared/config';
import type ConfigService from './ConfigService';
import type {IntifaceOutputConfig} from '../../plugins/intiface/shared/config';

test('a fresh config loads, persists, accepts edits, and resets through the real ConfigService', {timeout: 180000}, async t => {
    const directory = await mkdtemp(path.join(tmpdir(), 'ogb-fresh-config-'));
    const server = await createServer({
        configFile: false,
        appType: 'custom',
        server: {middlewareMode: true, hmr: false},
        optimizeDeps: {noDiscovery: true},
        ssr: {noExternal: ['electron', 'got']},
        oxc: {decorator: {legacy: true, emitDecoratorMetadata: true}},
        plugins: [
            {
                name: 'test-electron-host',
                enforce: 'pre',
                resolveId(id) {
                    if (id === 'got') return '\0test-updates';
                    return id === 'electron' ? '\0test-electron' : undefined;
                },
                load(id) {
                    if (id === '\0test-updates') return `
                        import {checks} from 'electron';
                        function request(url, {signal}) {
                            const response = Promise.withResolvers();
                            checks.push({signal, resolve: response.resolve});
                            return {json: () => response.promise};
                        }
                        export default {extend: () => request};
                    `;
                    if (id !== '\0test-electron') return;
                    return `
                        export const handlers = new Map();
                        export const checks = [];
                        export const app = {
                            isPackaged: true,
                            getPath: () => ${JSON.stringify(directory)},
                            getVersion: () => '2.0.0',
                            once() {},
                        };
                        export const shell = {openPath: async filename => filename};
                        export const ipcMain = {
                            handle: (channel, handler) => handlers.set(channel, handler),
                            removeHandler: channel => handlers.delete(channel),
                        };
                    `;
                },
            },
        ],
    });
    let store: ConfigService | undefined;
    t.after(async () => {
        await store?.dispose();
        await server.close();
        await rm(directory, {recursive: true, force: true});
    });
    const {default: ConfigServiceClass} = await server.ssrLoadModule('/src/main/services/ConfigService.ts');
    const {getDefaultConfig} = await server.ssrLoadModule('/src/common/application/configuration.ts') as typeof Configuration;
    const {handlers, checks} = await server.ssrLoadModule('electron');
    await t.test('history conflicts preserve both versions until the user reloads the external file', async () => {
        const {default: BackendDataService} = await server.ssrLoadModule('/src/main/services/BackendDataService.ts');
        const history = new BackendDataService();
        const filename = path.join(directory, 'backendData.json');
        await history.updateDeviceHistory('local', {});
        const external = {version: 1, deviceHistory: {external: {firstSeen: 1, lastSeen: 2}}};
        await writeFile(filename, JSON.stringify(external));
        assert.equal(await handlers.get('backendData:open')({}), filename);
        assert.deepEqual(history.getSaveError(), {changedFile: 'backendData.json'});
        assert.ok(history.getCached().deviceHistory.local);
        assert.deepEqual(JSON.parse(await readFile(filename, 'utf8')), external);
        await handlers.get('backendData:reload')({});
        assert.deepEqual(history.getCached(), external);
        assert.equal(history.getSaveError(), undefined);
        await history.dispose();
    });
    let snapshot: ConfigSnapshot;
    let broadcasts = 0;
    const window = {
        send(_channel: string, result: {ok: boolean; data: ConfigSnapshot}) {
            broadcasts++;
            if (result.ok) snapshot = result.data;
            return true;
        },
    };
    let rejectedSnapshot: ConfigSnapshot | undefined;
    const submit = async (edit: ConfigEdit) => {
        const result = configEditResultSchema.parse(await handlers.get('config:edit')({}, edit));
        if (!result.ok) {
            rejectedSnapshot = result.snapshot;
            assert.equal(result.snapshot.generation, snapshot.generation);
            throw new Error(result.error);
        }
        return result;
    };
    const edit = (next: unknown) => submit({
        generation: snapshot.generation,
        patches: configPatches(store!.getCached(), next as Config),
    });
    store = new ConfigServiceClass(window) as ConfigService;
    const {default: Updater} = await server.ssrLoadModule('/src/main/updater/index.ts');
    const updater = new Updater(store);

    assert.deepEqual(await store.get(), getDefaultConfig());
    assert.equal(store.getLoadError(), undefined);
    const filename = path.join(directory, 'config.json');
    assert.deepEqual(JSON.parse(await readFile(filename, 'utf8')), getDefaultConfig());
    await assert.rejects(readFile(path.join(directory, 'config.bak.1.json')), {code: 'ENOENT'});
    await assert.rejects(readFile(path.join(directory, 'config.bak.2.json')), {code: 'ENOENT'});
    await store.mutate(draft => { draft.plugins['vrchat']!['maxLevelParam'] = 'Test'; });
    assert.equal(store.getCached().plugins['vrchat']!['maxLevelParam'], 'Test');
    await store.mutate(draft => {
        draft.outputs.push({
            plugin: 'intiface',
            id: 'test',
            enabled: false,
            links: [{plugin: 'constant', kind: 'constant', level: 0.5, enabled: false}],
        });
    });
    await store.flush();
    const saved = JSON.parse(await readFile(filename, 'utf8'));
    assert.equal(saved.outputs[0].enabled, false);
    assert.equal(saved.outputs[0].links[0].enabled, false);
    const zone = getDefaultLinks()[1]!;
    await t.test('release channel edits persist and reject invalid choices', async () => {
        assert.equal(checks.length, 1, 'unrelated edits do not restart the update check');
        await edit({...store!.getCached(), releaseChannel: 'beta'});
        assert.equal(checks[0].signal.aborted, true);
        const stable = {
            version: '1.9.0',
            publishedAt: '2026-12-01T12:00:00Z',
            release: 'https://example.org/stable',
        };
        const beta = {...stable, version: '2.2.0-beta.1'};
        const manifest = {channels: {stable, beta}};
        checks[1].resolve(manifest);
        checks[0].resolve(manifest);
        await store!.flush();
        assert.equal(updater.getAvailableUpdate()?.version, beta.version);
        assert.equal(JSON.parse(await readFile(filename, 'utf8')).releaseChannel, 'beta');
        await assert.rejects(edit({...store!.getCached(), releaseChannel: 'auto'}), /releaseChannel/);
        await assert.rejects(edit({...store!.getCached(), releaseChannel: 'stable'}), /releaseChannel/);
        assert.equal(store!.getCached().releaseChannel, 'beta');
        const defaultChannel = {...store!.getCached()};
        delete defaultChannel.releaseChannel;
        await edit(defaultChannel);
        assert.equal(updater.getAvailableUpdate(), undefined);
        checks[2].resolve(manifest);
        await store!.flush();
        assert.equal(updater.getAvailableUpdate()?.version, stable.version);
        assert.equal(Object.hasOwn(JSON.parse(await readFile(filename, 'utf8')), 'releaseChannel'), false);
    });
    if (zone.kind !== 'vrchat.sps.socket') throw new Error('Expected socket link');
    await t.test('edits reply with only their own corrections and never broadcast the config', async () => {
        const before = broadcasts;
        const config = store!.getCached();
        const slider = structuredClone(config);
        slider.outputs[0]!.links[0]!['level'] = 0.75;
        assert.deepEqual(configPatches(config, slider), [{
            op: 'replace',
            path: ['outputs', 0, 'links', 0, 'level'],
            value: 0.75,
        }]);
        const normalized = {...config, plugins: structuredClone(config.plugins)};
        normalized.plugins['intiface']!['intifaceAddress'] = 'localhost:12345';
        const [ack, corrected] = await Promise.all([edit(slider), edit(normalized)]);
        assert.deepEqual(ack, {ok: true});
        assert.deepEqual(corrected, {
            ok: true,
            corrections: [{op: 'remove', path: ['plugins', 'intiface', 'intifaceAddress']}],
        });
        assert.equal(store!.getCached().outputs[0]!.links[0]!['level'], 0.75);
        assert.equal(broadcasts, before);
    });
    await t.test('a list edit can follow an unacknowledged address correction', async () => {
        const base = store!.getCached();
        const first = structuredClone(base);
        first.plugins['vrchat']!['oscProxy'] = ['9123'];
        const next = structuredClone(first);
        next.plugins['vrchat']!['oscProxy'] = ['9123', ''];
        const {generation} = snapshot;
        await Promise.all([
            edit(first),
            submit({generation, patches: configPatches(first, next)}),
        ]);
        assert.deepEqual(store!.getCached().plugins['vrchat']!['oscProxy'], ['localhost:9123', '']);
        await edit(base);
    });
    await t.test('a failed disk write broadcasts the live snapshot without rejecting the edit', async t => {
        const before = broadcasts;
        const config = store!.getCached();
        t.mock.method(fs, 'rename', async () => { throw new Error('file locked'); }, {times: 2});
        const next = structuredClone(config);
        next.outputs[0]!.links[0]!['level'] = 0.4;
        assert.deepEqual(await edit(next), {ok: true});
        await assert.rejects(store!.flush(), /file locked/);
        assert.equal(await handlers.get('config:open')({}), filename);
        assert.equal(broadcasts, before + 1);
        assert.deepEqual(snapshot.config, next);
        assert.match(String(store!.getSaveError()), /file locked/);
    });
    await t.test('opening settings sees live edits before the disk retry', async () => {
        const next = structuredClone(store!.getCached());
        next.outputs[0]!.links[0]!['level'] = 0.25;
        const saving = edit(next);
        await handlers.get('config:request')({});
        assert.deepEqual(snapshot.config, next);
        assert.deepEqual(await saving, {ok: true});
        assert.ok(store!.getSaveError());
        await store!.flush();
        assert.equal(store!.getSaveError(), undefined);
    });
    await edit({
        ...store.getCached(),
        outputs: [{
            plugin: 'intiface',
            id: 'modes',
            links: [{
                ...zone,
                plugs: {...zone.plugs, mode: 'movement', self: true, others: false},
                hands: {...zone.hands, mode: 'proximity'},
            }],
        }],
    });
    await store.flush();
    const modes = JSON.parse(await readFile(filename, 'utf8')).outputs[0].links[0];
    assert.deepEqual(modes.plugs, {mode: 'movement', self: true, others: false});
    assert.deepEqual(modes.hands, {mode: 'proximity', self: false, others: true});
    for (const invalid of [true, 'unknown']) {
        await assert.rejects(() => edit({
            ...store!.getCached(),
            outputs: [{plugin: 'intiface', id: 'invalid', links: [{...zone, hands: {...zone.hands, mode: invalid}}]}],
        }));
    }
    assert.equal(store.getCached().outputs[0]!.id, 'modes');
    const unknownLink = {
        plugin: 'uninstalled',
        kind: 'constant',
        level: 'opaque data owned by a different plugin',
        enabled: false,
        amount: 0.4,
        options: {nested: ['keep', 42, true]},
        mutators: [{kind: 'future-modifier', amount: 2}],
    };
    const unhandledLink = {plugin: 'vrchat', kind: 'vrchat.future', mutators: {private: ['opaque', 42]}};
    const unknownOutput = {plugin: 'uninstalled', id: 'modes', links: [unknownLink, unhandledLink], pluginOptions: {keep: true}};
    const unknownSettings = {version: 27, private: {keep: ['opaque', 42]}};
    const customOutput = {
        plugin: 'intiface',
        id: 'custom',
        updatesPerSecond: 0.25,
        linear: {min: -1.5, max: 2, restingTime: 0, extra: 'preserve'},
        links: [
            {plugin: 'constant', kind: 'constant', level: 1.25, extra: 42},
            {plugin: 'audio', kind: 'systemAudio', mutators: [{kind: 'scale', scale: -2}]},
            {
                ...zone,
                hands: {...zone.hands, extra: true},
                mutators: [{kind: 'deadZone', level: 3, extra: false}],
            },
        ],
    };
    await edit({
        ...store!.getCached(),
        plugins: {...store!.getCached().plugins, uninstalled: unknownSettings},
        outputs: [...store!.getCached().outputs, unknownOutput, customOutput],
    });
    await store.mutate(draft => { draft.plugins['vrchat']!['maxLevelParam'] = 'Preserve unknown settings'; });
    await store.flush();
    assert.deepEqual(JSON.parse(await readFile(filename, 'utf8')).outputs[1], unknownOutput);
    await store.dispose();
    store = new ConfigServiceClass(window) as ConfigService;
    assert.deepEqual((await store.get()).outputs[1], unknownOutput);
    assert.deepEqual(store.getCached().outputs[2], customOutput);
    assert.deepEqual(store.getCached().plugins['uninstalled'], unknownSettings);
    assert.equal(store.getLoadError(), undefined);
    for (const invalid of [
        {amount: 0.4},
        {kind: 42},
        {kind: 'future.link', enabled: 'yes'},
        {plugin: 'constant', kind: 'constant'},
        {plugin: 'constant', kind: 'constant', level: 'not a number'},
        {plugin: 'audio', kind: 'systemAudio', mutators: [{kind: 'deadZone', level: 0.2}]},
        {...zone, mutators: [{kind: 'future-modifier', amount: 2}]},
        {plugin: 'vrchat', kind: 'vrchat.avatarParameter', parameter: 42, mutators: []},
    ]) {
        await assert.rejects(() => edit({
            ...store!.getCached(),
            outputs: [{plugin: 'intiface', id: 'invalid', links: [invalid]}],
        }));
    }
    const incomplete = structuredClone(store.getCached());
    delete incomplete.plugins['vrchat']!['useOscQuery'];
    await assert.rejects(() => edit(incomplete));
    for (const version of [0, 1.5, 2]) {
        await assert.rejects(() => edit({
            ...store!.getCached(),
            plugins: {...store!.getCached().plugins, audio: {version}},
        }), /config version/);
    }
    await assert.rejects(() => edit({...store!.getCached(), version: 4}), /config version/);
    assert.equal(store.getCached().outputs[0]!.id, 'modes');
    await t.test('ordinary edits share a generation and apply in order after a reorder', async () => {
        const {generation} = snapshot;
        const config = store!.getCached();
        const reordered = {...config, outputs: [...config.outputs].reverse()};
        const toggle = (base: Config) => {
            const next = structuredClone(base);
            next.outputs[0]!.enabled = true;
            return submit({generation, patches: configPatches(base, next)});
        };
        await Promise.all([
            edit(reordered),
            toggle(reordered),
        ]);
        assert.equal(snapshot.generation, generation);
        assert.deepEqual(store!.getCached().outputs.map(output => output.id), reordered.outputs.map(output => output.id));
        assert.equal(store!.getCached().outputs[0]!.enabled, true);
        assert.equal(store!.getCached().outputs[2]!.enabled, config.outputs[0]!.enabled);
    });
    await t.test('failed edits return the previous snapshot and allow independent settings to save', async () => {
        const {generation} = snapshot;
        const config = store!.getCached();
        const invalid = {...config, outputs: config.outputs.slice(1), version: 4};
        const independent = structuredClone(config);
        independent.plugins['vrchat']!['maxLevelParam'] = 'Independent';
        await Promise.all([
            assert.rejects(edit(invalid), /config version/),
            edit(independent),
        ]);
        assert.deepEqual(rejectedSnapshot?.config, config);
        assert.deepEqual(store!.getCached(), independent);
        assert.equal(snapshot.generation, generation);
    });
    await t.test('external changes and live edits survive a conflict until explicit reload', async () => {
        await store!.flush();
        const generation = snapshot.generation;
        const external = JSON.stringify(getDefaultConfig(), null, 4);
        await writeFile(filename, external);
        const local = {...store!.getCached(), outputs: []};
        await edit(local);
        await assert.rejects(store!.flush(), /changed on disk/);
        assert.deepEqual(store!.getSaveError(), {changedFile: 'config.json'});
        assert.deepEqual(store!.getCached(), local);
        assert.equal(snapshot.generation, generation);
        assert.equal(await readFile(filename, 'utf8'), external);
        await handlers.get('config:reload')({});
        assert.deepEqual(store!.getCached(), getDefaultConfig());
        assert.equal(snapshot.generation, generation + 1);
        await assert.rejects(submit({generation, patches: []}), /Settings changed/);

        await writeFile(filename, '{"unfinished":');
        await edit({...snapshot.config, outputs: [customOutput]});
        await assert.rejects(store!.flush(), /changed on disk/);
        await assert.rejects(handlers.get('config:reload')({}), /Failed to load/);
        assert.ok(store!.getSaveError());
        assert.deepEqual(store!.getCached().outputs, [customOutput]);
        assert.equal(await readFile(filename, 'utf8'), '{"unfinished":');
    });
    const previousGeneration = snapshot!.generation;
    await handlers.get('config:reset')({});
    assert.equal(snapshot!.generation, previousGeneration + 1);
    assert.equal(store.getLoadError(), undefined);
    assert.deepEqual(await store.get(), getDefaultConfig());
    assert.deepEqual(JSON.parse(await readFile(filename, 'utf8')), getDefaultConfig());
    assert.deepEqual(snapshot!.config, getDefaultConfig());
    await store.dispose();
    await writeFile(filename, JSON.stringify({
        version: 4,
        useOscQuery: true,
        useIntifaceMdns: false,
        oscProxy: [],
        outputs: [{
            id: 'intiface.1.0',
            links: [
                {kind: 'constant', level: 0.2},
                {kind: 'systemAudio', mutators: []},
                {kind: 'vrchat.avatarParameter', parameter: 'Test', mutators: [{kind: 'motionBased'}]},
                {
                    kind: 'vrchat.sps.plug',
                    filter: {include: [], exclude: []},
                    ownHands: false,
                    otherHands: true,
                    mySockets: false,
                    otherSockets: true,
                    otherPlugs: true,
                    mutators: [],
                },
            ],
        }],
    }));
    store = new ConfigServiceClass(
        {send: () => true},
    ) as ConfigService;
    const upgraded = await store.get();
    assert.equal(store.getLoadError(), undefined);
    assert.equal(upgraded.outputs[0]!.plugin, 'intiface');
    assert.deepEqual((upgraded.outputs[0]! as IntifaceOutputConfig).links.map(link => link.plugin), ['constant', 'audio', 'vrchat', 'vrchat']);
    assert.deepEqual(JSON.parse(await readFile(filename, 'utf8')), upgraded);
    await writeFile(path.join(directory, 'config.txt'), 'audio=2\nall.key=Custom\nall.idle=0.25\n');
    await handlers.get('config:reset')({});
    assert.deepEqual(await store.get(), getDefaultConfig(), 'reset ignores the removed TXT format');
    await store.dispose();
    await rm(filename);
    store = new ConfigServiceClass(window) as ConfigService;
    assert.deepEqual(await store.get(), getDefaultConfig(), 'fresh startup also ignores TXT');
    assert.equal(store.getLoadError(), undefined);

    const invalid = {...getDefaultConfig(), extraRootSetting: true};
    await assert.rejects(() => edit(invalid), /top-level/);
    await store.dispose();
    await writeFile(filename, JSON.stringify(invalid));
    store = new ConfigServiceClass({send: () => true}) as ConfigService;
    await store.get();
    assert.match(store.getLoadError()!, /top-level/);
    await assert.rejects(() => store!.mutate(getDefaultConfig()), /top-level/);
    assert.deepEqual(JSON.parse(await readFile(filename, 'utf8')), invalid, 'invalid config must not be silently rewritten');

    await t.test('version-changing saves preserve and rotate config backups', async t => {
        const backup = path.join(directory, 'config.bak.1.json');
        const olderBackup = path.join(directory, 'config.bak.2.json');
        const legacyText = JSON.stringify(
            {
                version: 4,
                useOscQuery: true,
                useIntifaceMdns: false,
                oscProxy: [],
                outputs: [],
            },
            null,
            4,
        ) + '\n';
        const load = async (text: string) => {
            await store!.dispose();
            await writeFile(filename, text);
            store = new ConfigServiceClass({send: () => true}) as ConfigService;
            return await store.get();
        };
        const readBackups = async () => [
            await readFile(backup, 'utf8'),
            await readFile(olderBackup, 'utf8'),
        ];

        await writeFile(backup, 'previous backup\n');
        await writeFile(olderBackup, 'oldest backup to overwrite\n');
        await t.test('core upgrades copy the exact old file and rotate backup 1 over backup 2', async () => {
            const upgraded = await load(legacyText);
            assert.equal(store!.getLoadError(), undefined);
            assert.equal(upgraded.version, getDefaultConfig().version);
            assert.deepEqual(await readBackups(), [legacyText, 'previous backup\n']);
        });

        let pluginText: string;
        await t.test('plugin-only upgrades rotate once even when multiple plugin versions change', async () => {
            const {registerPluginConfiguration} = await server.ssrLoadModule('/src/common/application/pluginConfiguration.ts') as
                typeof import('../../common/application/pluginConfiguration');
            const unregister = ['example-one', 'example-two'].map(id => registerPluginConfiguration({
                id,
                defaults: {version: 2},
                upgrade(settings) { settings['upgraded'] = true; },
            }));
            try {
                const old = getDefaultConfig();
                old.plugins['example-one'] = {version: 1};
                old.plugins['example-two'] = {version: 1};
                pluginText = JSON.stringify(old, null, 3) + '\n';
                const upgraded = await load(pluginText);
                assert.equal(store!.getLoadError(), undefined);
                assert.equal(upgraded.version, old.version);
                assert.deepEqual(upgraded.plugins['example-one'], {version: 2, upgraded: true});
                assert.deepEqual(upgraded.plugins['example-two'], {version: 2, upgraded: true});
                assert.deepEqual(await readBackups(), [pluginText, legacyText]);
            } finally {
                for (const remove of unregister) remove();
            }
        });

        await t.test('normalization, ordinary saves and current-version reloads do not rotate backups', async () => {
            const old = getDefaultConfig();
            old.plugins['intiface']!['intifaceAddress'] = '127.0.0.1:12345';
            const loaded = await load(JSON.stringify(old));
            assert.equal(store!.getLoadError(), undefined);
            assert.equal(loaded.plugins['intiface']!['intifaceAddress'], undefined);
            await store!.mutate(draft => { draft.plugins['vrchat']!['maxLevelParam'] = 'Normal save'; });
            await store!.mutate(draft => { draft.plugins = Object.fromEntries(Object.entries(draft.plugins).reverse()); });
            await store!.flush();
            await load(await readFile(filename, 'utf8'));
            assert.equal(store!.getLoadError(), undefined);
            assert.deepEqual(await readBackups(), [pluginText!, legacyText]);
        });

        await t.test('invalid upgraded configs leave the original file and both backups untouched', async () => {
            const invalidText = legacyText.replace('"useOscQuery": true', '"useOscQuery": "invalid"');
            await load(invalidText);
            assert.ok(store!.getLoadError());
            await assert.rejects(() => store!.mutate(getDefaultConfig()));
            assert.equal(await readFile(filename, 'utf8'), invalidText);
            assert.deepEqual(await readBackups(), [pluginText!, legacyText]);
        });

        await t.test('fresh creation and reset preserve existing backups', async () => {
            await store!.dispose();
            await rm(filename);
            store = new ConfigServiceClass({send: () => true}) as ConfigService;
            assert.deepEqual(await store.get(), getDefaultConfig());
            await handlers.get('config:reset')({});
            assert.deepEqual(await store.get(), getDefaultConfig());
            assert.deepEqual(await readBackups(), [pluginText!, legacyText]);
        });

        await t.test('backup rotation errors block the upgrade instead of overwriting the config', async () => {
            await rm(olderBackup);
            await mkdir(olderBackup);
            await load(legacyText);
            assert.ok(store!.getLoadError());
            await assert.rejects(() => store!.mutate(getDefaultConfig()));
            assert.equal(await readFile(filename, 'utf8'), legacyText);
            assert.equal(await readFile(backup, 'utf8'), pluginText!);
        });

        await t.test('backup copy errors block the upgrade and retain backup 1 as backup 2', async t => {
            await rm(olderBackup, {recursive: true});
            const copyFile = fs.copyFile;
            t.mock.method(fs, 'copyFile', async (...args: Parameters<typeof fs.copyFile>) => {
                if (args[0] === filename && args[1] === backup) throw new Error('Backup copy failed');
                return await copyFile(...args);
            });
            await load(legacyText);
            assert.match(store!.getLoadError()!, /Backup copy failed/);
            await assert.rejects(() => store!.mutate(getDefaultConfig()), /Backup copy failed/);
            assert.equal(await readFile(filename, 'utf8'), legacyText);
            assert.equal(await readFile(olderBackup, 'utf8'), pluginText!);
            await assert.rejects(readFile(backup), {code: 'ENOENT'});
        });
    });
});
