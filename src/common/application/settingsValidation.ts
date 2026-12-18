/// <reference types="vite/client" />
import {z} from 'zod';
import {settingsStateSchema} from '../ipcContract';
import {pluginFields} from './pluginFields';

export interface PluginSettingsFields {}

const plugins = import.meta.glob<{settingsSchema?: z.ZodObject}>(
    '../../plugins/*/shared/ipc.ts',
    {eager: true},
);
const fields = pluginFields<PluginSettingsFields>(
    Object.values(plugins).map(plugin => plugin.settingsSchema),
    settingsStateSchema.shape,
);
export const settingsSchema = z.looseObject({...settingsStateSchema.shape, ...fields});
export type SettingsStatePayload = z.infer<typeof settingsSchema>;
