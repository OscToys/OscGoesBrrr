import {z} from 'zod';

export const settingsSchema = z.object({
    intifaceConnected: z.boolean(),
    intifaceConnectedAddress: z.string().optional(),
    intifaceAddressOffSubnet: z.boolean(),
});
type IntifaceFields = typeof settingsSchema.shape;

declare module '../../../common/application/settingsValidation' {
    interface PluginSettingsFields extends IntifaceFields {}
}

