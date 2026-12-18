import {z} from 'zod';

export function resultSchema<TData, TError>(data: z.ZodType<TData>, error: z.ZodType<TError>) {
    return z.discriminatedUnion('ok', [
        z.object({ok: z.literal(true), data}),
        z.object({ok: z.literal(false), error}),
    ]);
}

export type Result<TData, TError = string> = z.infer<ReturnType<typeof resultSchema<TData, TError>>>;

