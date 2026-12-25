import got from 'got';
import semver from 'semver';
import {z} from 'zod';
import type {Config} from '../../common/application/configTypes';

const httpsUrl = z.url({protocol: /^https$/});
const version = z.string().refine(value => semver.valid(value) !== null);
const manifest = z.object({
    channels: z.object({
        stable: z.unknown().optional(),
        beta: z.unknown().optional(),
    }),
});
const channel = z.object({
    version,
    publishedAt: z.iso.datetime(),
    release: httpsUrl,
    artifacts: z.record(z.string(), z.unknown()).optional().catch(undefined),
});
const artifact = z.object({
    url: httpsUrl.optional().catch(undefined),
    size: z.int().positive().optional().catch(undefined),
    link: httpsUrl.optional().catch(undefined),
});

// Got runs beforeRequest for each hop, including redirects to asset storage.
export const updateHttp = got.extend({
    hooks: {
        beforeRequest: [
            options => {
                if (options.url?.protocol !== 'https:') throw new Error('Updates require HTTPS');
            },
        ],
    },
});

export function manifestUrl(installed: string) {
    const url = new URL('https://updates.osc.toys/v2.json');
    url.searchParams.set('version', installed);
    return url;
}

export function selectUpdate(
    json: unknown,
    installed: string,
    key?: string,
    rosetta = false,
    preference?: Config['releaseChannel'],
) {
    const {channels} = manifest.parse(json);
    const selected = channels[preference ?? 'stable'];
    if (selected === undefined) return;
    const release = channel.parse(selected);
    const file = key ? artifact.safeParse(release.artifacts?.[key]).data : undefined;
    const download = file?.url && file.size ? {url: file.url, size: file.size} : undefined;
    const switchToNative = rosetta && key === 'macArm64Zip' && download;
    if (!switchToNative && installed === release.version) return;
    return {
        version: release.version,
        link: file?.link ?? release.release,
        download,
    };
}
