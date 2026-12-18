import {z} from 'zod';

const vrchatSchema = z.object({
    connected: z.boolean(),
    diagnostics: z.object({
        hasSpsZones: z.boolean(),
        hapticsDisabled: z.boolean(),
        outdatedAvatarDetected: z.boolean(),
        oscEnabled: z.boolean(),
        selfInteract: z.boolean(),
        everyoneInteract: z.boolean(),
        loggingFull: z.boolean(),
        oscStartup: z.boolean(),
        oscStartupText: z.string().optional(),
        ogbOscPort: z.number().optional(),
        ogbOscqueryPort: z.number().optional(),
        vrcOscPort: z.number().optional(),
        vrcOscqueryPort: z.number().optional(),
        oscStatus: z.enum(['connected', 'socketStarting', 'waitingForFirstPacket', 'stale']),
        oscqueryStatus: z.enum([
            'success',
            'searching',
            'failedToConnectHttpServer',
            'vrchatOscqueryBroadcastNotFound',
            'unknownError',
        ]),
        oscqueryWaitingForBulk: z.boolean(),
        logsFound: z.boolean(),
        detectedVrcConfigDirs: z.array(z.string()),
    }),
    detectedSpsPlugIds: z.array(z.string()),
    detectedSpsSocketIds: z.array(z.string()),
    detectedSpsTouchZoneIds: z.array(z.string()),
});
export const settingsSchema = z.object({vrchat: vrchatSchema});
type VrchatFields = typeof settingsSchema.shape;
export type SettingsStateVrchat = z.infer<typeof vrchatSchema>;
export type OscStatus = SettingsStateVrchat['diagnostics']['oscStatus'];
export type OscqueryStatus = SettingsStateVrchat['diagnostics']['oscqueryStatus'];

export interface VrchatIpcInvokeMap {
    'oscStatus:get': {args: []; result: string};
    'avatarParams:get': {args: []; result: Map<string, unknown>};
}

declare module '../../../common/application/settingsValidation' {
    interface PluginSettingsFields extends VrchatFields {}
}

declare module '../../../common/application/ipcContract' {
    interface IpcInvokeMap extends VrchatIpcInvokeMap {}
}
