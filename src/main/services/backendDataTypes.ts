import type {z} from 'zod';
import type {PluginDeviceHistoryData} from '../plugins/deviceHistory';
import type {backendDataSchema} from './backendDataValidation';

export type BackendData = z.infer<typeof backendDataSchema>;
export type DeviceHistory = BackendData['deviceHistory'];
export type DeviceHistoryItem = DeviceHistory[string];

export function recordDeviceHistory(
    history: DeviceHistory,
    id: string,
    data: PluginDeviceHistoryData,
    now: number,
): void {
    history[id] = {
        ...data,
        firstSeen: history[id]?.firstSeen ?? now,
        lastSeen: now,
    };
}
