import type {KeysOfUnion} from 'type-fest';
import {z} from 'zod';

export const messageIdSchema = z.uint32();
const rangeSchema = z.tuple([z.int32(), z.int32()]);
const capabilitiesSchema = z.looseObject({
    Value: rangeSchema.optional(),
    Duration: rangeSchema.optional(),
});
const featureSchema = z.looseObject({
    FeatureIndex: z.uint32(),
    FeatureDescription: z.string(),
    Output: z.record(z.string(), capabilitiesSchema.optional()).nullish(),
});
export type IntifaceFeatureInformation = z.infer<typeof featureSchema>;

export function supportsLinearPreference(feature: IntifaceFeatureInformation): boolean {
    const outputs = feature.Output;
    return Boolean(outputs?.['Oscillate'] && (outputs['HwPositionWithDuration'] || outputs['Position']));
}

export function selectIntifaceOutput(feature: IntifaceFeatureInformation, preferLinear = false): IntifaceOutputType | undefined {
    const outputs = feature.Output;
    if (supportsLinearPreference(feature)) {
        return preferLinear ? (outputs?.['HwPositionWithDuration'] ? 'HwPositionWithDuration' : 'Position') : 'Oscillate';
    }
    return (['Vibrate', 'Oscillate', 'Constrict', 'Rotate', 'HwPositionWithDuration', 'Position'] as const)
        .find(type => outputs?.[type]);
}

const deviceSchema = z.looseObject({
    DeviceIndex: z.uint32(),
    DeviceName: z.string(),
    DeviceDisplayName: z.string().optional(),
    DeviceFeatures: z.record(z.string(), featureSchema),
});
export type Device = z.infer<typeof deviceSchema>;

export const selectionSchema = z.looseObject({
    device: deviceSchema,
    feature: featureSchema,
    selectedOutput: z.string(),
});
export type IntifaceDeviceFeatureSelection = z.infer<typeof selectionSchema>;

const scalarSchema = z.object({Value: z.int32()});
const commandSchema = z.union([
    z.object({Vibrate: scalarSchema}),
    z.object({Rotate: scalarSchema}),
    z.object({Oscillate: scalarSchema}),
    z.object({Constrict: scalarSchema}),
    z.object({Position: scalarSchema}),
    z.object({HwPositionWithDuration: scalarSchema.extend({Duration: z.uint32()})}),
]);
export type IntifaceOutputCommand = z.infer<typeof commandSchema>;
export type IntifaceKnownOutputType = KeysOfUnion<IntifaceOutputCommand>;
export type IntifaceOutputType = IntifaceKnownOutputType | (string & {});

const messageSchema = z.looseObject({Id: messageIdSchema});
const messages = {
    Ok: messageSchema,
    Error: messageSchema.extend({
        ErrorMessage: z.string(),
        ErrorCode: z.uint32(),
    }),
    DeviceList: messageSchema.extend({Devices: z.record(z.string(), deviceSchema)}),
    OutputCmd: messageSchema.extend({
        DeviceIndex: z.uint32(),
        FeatureIndex: z.uint32(),
        Command: commandSchema,
    }),
    RequestServerInfo: messageSchema.extend({
        ClientName: z.string(),
        ProtocolVersionMajor: z.uint32(),
        ProtocolVersionMinor: z.uint32(),
    }),
    RequestDeviceList: messageSchema,
    StartScanning: messageSchema,
    StopScanning: messageSchema,
};

// Unrecognized message types still need a valid correlation ID.
export const packetSchema = z.array(z.object(messages).partial().catchall(messageSchema));
export type IntifacePacket = z.infer<typeof packetSchema>;
export type IntifaceKnownMessagePayloadMap = {
    [K in keyof typeof messages]: z.infer<typeof messages[K]>
};

export type IntifaceKnownMessageType = keyof IntifaceKnownMessagePayloadMap;

export type IntifaceKnownMessageWithType = {
    [K in IntifaceKnownMessageType]: { type: K } & IntifaceKnownMessagePayloadMap[K]
}[IntifaceKnownMessageType];

export type IntifaceUnknownMessageWithType = z.infer<typeof messageSchema> & {type: string};

export type IntifaceMessageWithType = IntifaceKnownMessageWithType | IntifaceUnknownMessageWithType;

export type IntifaceSendMessageWithType = {
    [K in IntifaceKnownMessageType]: { type: K } & Omit<IntifaceKnownMessagePayloadMap[K], 'Id'>
}[IntifaceKnownMessageType];
