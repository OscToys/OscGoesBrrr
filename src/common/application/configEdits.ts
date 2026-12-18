import {enablePatches, original, produceWithPatches} from 'immer';
import {z} from 'zod';
import {configSchema, type Config} from './configTypes';

enablePatches();

export const configSnapshotSchema = z.object({generation: z.int(), config: configSchema});
export type ConfigSnapshot = z.infer<typeof configSnapshotSchema>;

const keySchema = z.union([
    z.string().refine(key => !['__proto__', 'constructor', 'prototype'].includes(key)),
    z.int().nonnegative(),
]);
const patchSchema = z.object({
    op: z.enum(['add', 'remove', 'replace']),
    path: z.array(keySchema).min(1),
    value: z.unknown().optional(),
});
export const configEditSchema = z.object({generation: z.int(), patches: z.array(patchSchema)});
export type ConfigEdit = z.infer<typeof configEditSchema>;

export const configEditResultSchema = z.discriminatedUnion('ok', [
    z.object({ok: z.literal(true), corrections: z.array(patchSchema).optional()}),
    z.object({ok: z.literal(false), error: z.string(), snapshot: configSnapshotSchema}),
]);
export type ConfigEditResult = z.infer<typeof configEditResultSchema>;

export function configPatches(before: Config, after: Config): ConfigEdit['patches'] {
    const [, patches] = produceWithPatches(before, draft => updateDraft(draft, after));
    return patches;
}

// Jotai supplies immutable snapshots. Only touch changed branches so Immer
// records a slider move at its numeric field, even inside nested lists.
function updateDraft(draft: Record<string, unknown>, next: Record<string, unknown>) {
    const before = original(draft)!;
    if (Array.isArray(draft) && Array.isArray(next)) {
        if (draft.length !== next.length) {
            // A removal shifts the remaining items. Move them as units.
            draft.length = next.length;
            Object.assign(draft, next);
            return;
        }
    } else {
        for (const key of Object.keys(before)) {
            if (!Object.hasOwn(next, key)) delete draft[key];
        }
    }
    for (const [key, value] of Object.entries(next)) {
        const previous = before[key];
        if (Object.is(previous, value) && Object.hasOwn(before, key)) continue;
        if (isObject(previous) && isObject(value) && Array.isArray(previous) === Array.isArray(value)) {
            updateDraft(draft[key] as Record<string, unknown>, value);
        } else {
            draft[key] = value;
        }
    }
}

function isObject(value: unknown): value is Record<string, unknown> {
    return value !== null && typeof value === 'object';
}
