import {z} from 'zod';
import {historyDataSchema} from '../plugins/deviceHistory';
import {validateInPlace} from '../validateInPlace';

const historyItemSchema = historyDataSchema.extend({
    firstSeen: z.number(),
    lastSeen: z.number(),
});
export const backendDataSchema = z.looseObject({
    version: z.number(),
    deviceHistory: z.record(z.string(), historyItemSchema),
});

export function parseBackendData(raw: unknown) {
    return validateInPlace(backendDataSchema, raw);
}
