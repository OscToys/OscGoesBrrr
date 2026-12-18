import {z} from 'zod';
import {selectionSchema} from './IntifaceProtocol';
import type {DeviceHistoryItem} from '../../../main/services/backendDataTypes';

export const historySchema = z.object({intiface: selectionSchema});
export type IntifaceDeviceHistoryData = z.infer<typeof historySchema>;
type IntifaceHistoryFields = typeof historySchema.shape;

declare module '../../../main/plugins/deviceHistory' {
    interface PluginHistoryFields extends IntifaceHistoryFields {}
}

export function isIntifaceDeviceHistory(
    id: string,
    item: DeviceHistoryItem,
): item is DeviceHistoryItem & IntifaceDeviceHistoryData {
    return id.startsWith('intiface.') && 'intiface' in item;
}
