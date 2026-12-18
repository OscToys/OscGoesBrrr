import type {z} from 'zod';

export function validateInPlace<S extends z.ZodType>(schema: S, raw: unknown): z.input<S> {
    schema.parse(raw);
    // Zod can reorder keys in its copy. The state service compares JSON strings,
    // so a change in key order alone would cause it to rewrite the file on load.
    return raw as z.input<S>;
}
