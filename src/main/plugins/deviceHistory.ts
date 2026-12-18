import {z} from 'zod';
import {pluginFields} from '../../common/application/pluginFields';

export interface PluginHistoryFields {}

const plugins = import.meta.glob<{historySchema: z.ZodObject}>(
    '../../plugins/*/main/deviceHistory.ts',
    {eager: true},
);
const fields = pluginFields<PluginHistoryFields>(Object.values(plugins).map(plugin => plugin.historySchema));
export const historyDataSchema = z.looseObject(fields).partial();
export type PluginDeviceHistoryData = z.infer<typeof historyDataSchema>;
