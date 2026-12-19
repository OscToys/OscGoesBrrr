import got from 'got';
import semver from 'semver';
import {z} from 'zod';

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
) {
    const {channels} = manifest.parse(json);
    let selected = channels.stable;
    if (semver.prerelease(installed)?.[0] === 'beta') {
        // Compare just the version numbers before parsing the winning channel.
        const candidate = z.object({version});
        const stable = candidate.safeParse(channels.stable).data;
        const beta = candidate.safeParse(channels.beta).data;
        if (beta && (!stable || semver.gt(beta.version, stable.version))) selected = channels.beta;
    }
    const release = channel.parse(selected);
    // Exercise the normal install path against the previous beta just for this test build.
    const testDowngrade = installed === '2.1.46-beta.1' && release.version === '2.1.46-beta.0';
    if (!testDowngrade && semver.gt(installed, release.version)) return;
    const file = key ? artifact.safeParse(release.artifacts?.[key]).data : undefined;
    const download = file?.url && file.size ? {url: file.url, size: file.size} : undefined;
    const switchToNative = rosetta && key === 'macArm64Zip' && download;
    if (!switchToNative && semver.eq(installed, release.version)) return;
    return {
        version: release.version,
        link: file?.link ?? release.release,
        download,
    };
}
