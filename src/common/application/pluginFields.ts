import type {z} from 'zod';

/**
 * Plugin modules extend a shared interface with the shape of their own Zod schema.
 * Vite discovers those modules at runtime, so only the merged shape needs an assertion.
 */
export function pluginFields<Fields extends object>(schemas: (z.ZodObject | undefined)[], base: z.ZodRawShape = {}) {
    const fields: z.ZodRawShape = {};
    for (const schema of schemas) {
        if (!schema) continue;
        for (const key of Object.keys(schema.shape)) {
            if (Object.hasOwn(base, key) || Object.hasOwn(fields, key)) {
                throw new Error(`Duplicate plugin field: ${key}`);
            }
        }
        Object.assign(fields, schema.shape);
    }
    return fields as {[K in keyof Fields]: Fields[K]};
}
