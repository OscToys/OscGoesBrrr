import {z} from 'zod';
import type {Result} from './result';

// IPC preserves non-finite samples, so one overflow shouldn't invalidate the settings snapshot.
const telemetryNumber = z.custom<number>(value => typeof value === 'number');

const outputDeviceSchema = z.object({
    plugin: z.string(),
    id: z.string(),
    name: z.string(),
    connected: z.boolean(),
    showLinearActuatorOptions: z.boolean(),
    supportsLinearPreference: z.boolean(),
    currentLevel: telemetryNumber,
    lastLinkValues: z.array(telemetryNumber),
});
export type OutputDeviceInfo = z.infer<typeof outputDeviceSchema>;

const availableUpdateSchema = z.object({
    version: z.string().optional(),
    downloadUrl: z.string().optional(),
    status: z.enum(['downloading', 'installIpc', 'download', 'error']),
});
export type AvailableUpdateInfo = z.infer<typeof availableUpdateSchema>;

export const settingsStateSchema = z.object({
    outputs: z.array(outputDeviceSchema),
    updateAvailable: availableUpdateSchema.optional(),
});
export type SettingsStatePayload = z.infer<typeof settingsStateSchema>;

export interface IpcInvokeMap<TConfig = unknown> {
    'app:version': {args: []; result: string};
    'updater:install': {args: []; result: void};
    'config:request': {args: []; result: void};
    'config:reset': {args: []; result: void};
    'config:open': {args: []; result: string};
    'backendData:reset': {args: []; result: void};
    'backendData:open': {args: []; result: string};
    'settings-state:request': {args: []; result: void};
    'config:set': {args: [TConfig]; result: void};
    'log:history': {args: []; result: string[]};
}

export interface IpcEventMap<TConfig = unknown, TSettings extends SettingsStatePayload = SettingsStatePayload> {
    'log:line': [string];
    'config:changed': [Result<TConfig>];
    'settings-state:changed': [Result<TSettings>];
}

export type IpcInvokeChannel = keyof IpcInvokeMap;
export type IpcInvokeArgs<C extends IpcInvokeChannel> = IpcInvokeMap[C]['args'];
export type IpcInvokeResult<C extends IpcInvokeChannel> = IpcInvokeMap[C]['result'];

export type IpcEventChannel = keyof IpcEventMap;
export type IpcEventArgs<C extends IpcEventChannel> = IpcEventMap[C];
