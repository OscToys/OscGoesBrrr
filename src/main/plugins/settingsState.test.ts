import assert from 'node:assert/strict';
import {test} from 'node:test';
import {Plugin} from './Plugin';
import {collectPluginSettings} from './settingsState';
import type OutputController from '../OutputController';
import type {OutputDeviceInfo} from '../../common/application/ipcContract';
import {settingsStateSchema} from '../../common/ipcContract';

function outputInfo(id: string): OutputDeviceInfo {
    return {
        plugin: id,
        id,
        name: id,
        connected: true,
        showLinearActuatorOptions: false,
        supportsLinearPreference: false,
        currentLevel: 0,
        lastLinkValues: [],
    };
}

test('live output telemetry accepts non-finite numbers and rejects non-numbers', () => {
    const output = outputInfo('test');
    output.lastLinkValues = [NaN, Infinity, -Infinity, 0.5];
    for (const currentLevel of output.lastLinkValues) {
        const state = {outputs: [{...output, currentLevel}]};
        assert.deepEqual(settingsStateSchema.parse(state), state);
    }
    assert.throws(() => settingsStateSchema.parse({outputs: [{...output, currentLevel: null}]}));
    assert.throws(() => settingsStateSchema.parse({outputs: [{...output, lastLinkValues: ['1']}]}));
});

test('plugin settings preserve all output contributions and pass the same controller snapshot', async () => {
    const outputs: OutputController[] = [];
    class FakePlugin extends Plugin {
        constructor(readonly id: string) { super(); }
        override async settingsState(snapshot: readonly OutputController[]) {
            assert.equal(snapshot, outputs);
            return {outputs: [outputInfo(this.id)]};
        }
    }
    const state = await collectPluginSettings([new FakePlugin('a'), new FakePlugin('b')], outputs);
    assert.deepEqual(state.outputs.map(output => output.id), ['a', 'b']);
    assert.deepEqual(await collectPluginSettings([], outputs), {outputs: []});
});

test('plugin settings failures propagate instead of publishing incomplete state', async () => {
    class FailingPlugin extends Plugin {
    readonly id = 'test.FailingPlugin';
        override async settingsState(): Promise<never> { throw new Error('Invalid saved state'); }
    }
    await assert.rejects(collectPluginSettings([new FailingPlugin()], []), /Invalid saved state/);
});
