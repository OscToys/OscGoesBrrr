import {existsSync, readFileSync, writeFileSync} from 'node:fs';
import path from 'node:path';
import semver from 'semver';

const [, , channel, directory] = process.argv;
if (channel !== 'stable' && channel !== 'beta') throw new Error('Unknown release channel');
const release = JSON.parse(readFileSync(0, 'utf8'));
const version = release.tag_name.replace(/^v/, '');
if (release.draft || release.prerelease !== (channel === 'beta') || !release.published_at) {
    throw new Error('Unexpected release status');
}
if (!semver.valid(version)) throw new Error('Invalid release version');

const file = path.join(directory, 'v2.json');
const legacyFile = path.join(directory, 'updates.json');
const manifest = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : {channels: {}};
const previous = manifest.channels[channel]?.version;
const legacyVersion = channel === 'stable' && existsSync(legacyFile)
    ? JSON.parse(readFileSync(legacyFile, 'utf8')).latestVersion
    : undefined;
if ([previous, legacyVersion].some(value => value && semver.gt(value, version))) {
    console.log(`Skipping stale ${channel} release ${version}`);
    process.exit(0);
}

function https(url) {
    if (new URL(url).protocol !== 'https:') throw new Error('Release URLs must use HTTPS');
    return url;
}

function artifact(platform, extension) {
    const name = `OscGoesBrrr-${platform}-${version}.${extension}`;
    const asset = release.assets.find(item => item.name === name);
    if (!asset) throw new Error(`Missing release asset: ${name}`);
    if (!Number.isSafeInteger(asset.size) || asset.size <= 0) throw new Error(`Invalid asset size: ${name}`);
    return {url: https(asset.browser_download_url), size: asset.size};
}

const artifacts = {
    windowsX64Setup: artifact('windows-setup', 'exe'),
    windowsX64Portable: artifact('windows-portable', 'exe'),
    macArm64Dmg: artifact('macos-arm64', 'dmg'),
    macArm64Zip: artifact('macos-arm64', 'zip'),
    macX64Dmg: artifact('macos-x64', 'dmg'),
    macX64Zip: artifact('macos-x64', 'zip'),
    linuxX64AppImage: artifact('linux', 'AppImage'),
    linuxX64Rpm: artifact('linux', 'rpm'),
};
manifest.channels[channel] = {
    version,
    publishedAt: release.published_at,
    release: https(release.html_url),
    artifacts,
};
writeFileSync(file, JSON.stringify(manifest, null, 2) + '\n');

// Older clients only follow stable releases.
if (channel === 'stable') {
    const legacy = {
        latestVersion: version,
        latestInstaller: artifacts.windowsX64Setup.url,
        downloadUrls: {
            generic: release.html_url,
            windowsSetup: artifacts.windowsX64Setup.url,
            windowsPortable: artifacts.windowsX64Portable.url,
            linuxAppImage: artifacts.linuxX64AppImage.url,
            linuxRpm: artifacts.linuxX64Rpm.url,
        },
    };
    writeFileSync(legacyFile, JSON.stringify(legacy, null, 2) + '\n');
}
