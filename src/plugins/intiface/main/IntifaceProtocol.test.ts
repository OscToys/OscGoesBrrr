import assert from 'node:assert/strict';
import {test} from 'node:test';
import {packetSchema, selectionSchema} from './IntifaceProtocol';

test('unknown messages keep their fields and require unsigned 32-bit IDs', () => {
    const packet = [{Future: {Id: 0xffffffff, Extra: true}}, {Ok: {Id: 0}}];
    assert.deepEqual(packetSchema.parse(packet), packet);
    for (const Id of [-1, 0x100000000, 1.5, '1', undefined]) {
        assert.throws(() => packetSchema.parse([{Future: {Id}}]));
    }
    assert.throws(() => packetSchema.parse([{Error: {Id: 1}}]));
});

test('device lists and saved features allow new capabilities and enforce signed 32-bit ranges', () => {
    const feature = {
        FeatureIndex: 1,
        FeatureDescription: 'Test',
        Output: {Future: {Value: [-2147483648, 2147483647], Extra: true}},
    };
    const device = {
        DeviceIndex: 0,
        DeviceName: 'Test',
        DeviceFeatures: {'1': feature},
    };
    const packet = [{DeviceList: {Id: 1, Devices: {'0': device}}}];
    const selection = {device, feature, selectedOutput: 'Future'};
    assert.deepEqual(packetSchema.parse(packet), packet);
    assert.deepEqual(selectionSchema.parse(selection), selection);
    feature.Output.Future.Value[1] = 2147483648;
    assert.throws(() => packetSchema.parse(packet));
    assert.throws(() => selectionSchema.parse(selection));
});
