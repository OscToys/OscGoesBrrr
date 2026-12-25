import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {mkdtempSync, readFileSync, rmSync} from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {test} from 'node:test';
import {manifestUrl, selectUpdate, updateHttp} from './manifest';

const url = 'https://cdn.example.org/setup.exe';
const size = 123456;
const link = 'https://example.org/install';
const stable = {
    version: '2.0.0',
    publishedAt: '2026-12-01T12:00:00Z',
    release: 'https://example.org/releases/2',
    artifacts: {
        windowsX64Setup: {url, size},
        linuxX64Rpm: 42,
    },
};

test('sends the complete installed version in the query string', () => {
    assert.equal(
        manifestUrl('2.1.0-beta.1+build.2').href,
        'https://updates.osc.toys/v2.json?version=2.1.0-beta.1%2Bbuild.2',
    );
});

test('ignores unrelated artifacts, channels and future metadata', () => {
    const channels = {
        stable,
        beta: {version: '3.0.0-beta.1'},
        future: null,
    };
    const update = selectUpdate({channels}, '1.0.0', 'windowsX64Setup');
    assert.deepEqual(update, {
        version: stable.version,
        link: stable.release,
        download: {url, size},
    });
    assert.equal(selectUpdate({channels}, '2.0.0'), undefined);
    assert.equal(selectUpdate({channels}, '2.1.0')?.version, stable.version);
    assert.equal(selectUpdate({channels}, '2.0.0+build.2')?.version, stable.version);
});

test('Rosetta can switch to a native download at the same version', () => {
    const macArm64Zip = {url: 'https://example.org/arm64.zip', size};
    const release = {...stable, artifacts: {macArm64Zip}};
    const json = {channels: {stable: release}};
    const key = 'macArm64Zip';
    assert.deepEqual(selectUpdate(json, stable.version, key, true)?.download, macArm64Zip);
    assert.equal(selectUpdate(json, stable.version, key), undefined);
    assert.deepEqual(selectUpdate(json, '2.1.0', key, true)?.download, macArm64Zip);
    assert.equal(selectUpdate({channels: {stable}}, stable.version, key, true), undefined);
});

test('switching channels offers the selected version in either direction', () => {
    const beta = {...stable, version: '2.1.0-beta.1'};
    const json = {channels: {stable, beta}};
    const check = (installed: string, preference?: 'beta') => selectUpdate(
        json,
        installed,
        'windowsX64Setup',
        false,
        preference,
    );
    assert.equal(check('2.0.0', 'beta')?.version, beta.version);
    assert.equal(check('2.0.0-beta.1')?.version, stable.version);
    assert.equal(check(beta.version)?.version, stable.version);
    assert.deepEqual(check(beta.version)?.download, {url, size});
});

test('beta stays on its own release even when stable is newer', () => {
    const beta = {...stable, version: '2.0.0-beta.1'};
    const check = (installed: string, channels: unknown) => selectUpdate(
        {channels},
        installed,
        undefined,
        false,
        'beta',
    );
    const channels = {stable, beta};
    assert.equal(check(beta.version, channels), undefined);
    assert.equal(check('2.0.0-beta.0', channels)?.version, beta.version);
    assert.equal(check('2.0.0-beta.2', channels)?.version, beta.version);
    assert.equal(check(stable.version, channels)?.version, beta.version);
    assert.equal(check('1.0.0', {stable}), undefined);
    assert.equal(check('1.0.0', {beta})?.version, beta.version);
    assert.throws(() => check('1.0.0', {stable, beta: {version: 'invalid'}}));
});

test('manual links and release fallback never become automatic downloads', () => {
    function select(file: unknown) {
        const release = {...stable, artifacts: {windowsX64Setup: file}};
        return selectUpdate({channels: {stable: release}}, '1.0.0', 'windowsX64Setup');
    }
    assert.deepEqual(select({link}), {version: stable.version, link, download: undefined});
    assert.deepEqual(select({link, url, size}), {
        version: stable.version,
        link,
        download: {url, size},
    });
    for (const badSize of [undefined, null, -1, 0, 1.5, '1']) {
        assert.deepEqual(select({link, url, size: badSize}), {
            version: stable.version,
            link,
            download: undefined,
        });
    }
    for (const file of [
        undefined,
        null,
        {newFormat: url},
        {link: 'file:///bad'},
        {url: 'http://example.org', size},
    ]) {
        assert.deepEqual(select(file), {
            version: stable.version,
            link: stable.release,
            download: undefined,
        });
    }
});

test('requires HTTPS for the release page and update requests', async () => {
    const bad = {...stable, release: 'http://example.org'};
    assert.throws(() => selectUpdate({channels: {stable: bad}}, '1.0.0'));
    await assert.rejects(updateHttp('http://example.invalid'), /Updates require HTTPS/);
});

test('CI publishes both channels independently and maintains stable legacy URLs', t => {
    const dir = mkdtempSync(path.join(os.tmpdir(), 'ogb-manifest-'));
    t.after(() => rmSync(dir, {recursive: true, force: true}));
    const read = (name: string) => JSON.parse(readFileSync(path.join(dir, name), 'utf8'));
    function publish(channel: string, version: string) {
        const files = [
            'windows-setup.exe',
            'windows-portable.exe',
            'macos-arm64.dmg',
            'macos-arm64.zip',
            'macos-x64.dmg',
            'macos-x64.zip',
            'linux.AppImage',
            'linux.rpm',
        ];
        const input = JSON.stringify({
            tag_name: 'v' + version,
            html_url: stable.release,
            published_at: stable.publishedAt,
            prerelease: channel === 'beta',
            assets: files.map(file => ({
                name: 'OscGoesBrrr-' + file.replace('.', `-${version}.`),
                browser_download_url: `https://cdn.example.org/${version}/${file}`,
                size,
            })),
        });
        execFileSync(process.execPath, ['scripts/updateManifest.js', channel, dir], {input});
    }
    publish('stable', '2.0.0');
    const legacy = read('updates.json');
    assert.equal(legacy.latestInstaller, 'https://cdn.example.org/2.0.0/windows-setup.exe');
    publish('beta', '2.1.0-beta.1');
    assert.deepEqual(read('updates.json'), legacy);
    const json = read('v2.json');
    assert.deepEqual(selectUpdate(json, '1.0.0', 'macArm64Zip')?.download, {
        url: 'https://cdn.example.org/2.0.0/macos-arm64.zip',
        size,
    });
    assert.equal(
        selectUpdate(
            json,
            '2.1.0-beta.0',
            'linuxX64AppImage',
            false,
            'beta',
        )?.download?.url,
        'https://cdn.example.org/2.1.0-beta.1/linux.AppImage',
    );
    publish('stable', '2.1.0');
    assert.deepEqual(read('v2.json').channels.beta, json.channels.beta);
    publish('beta', '2.2.0-beta.10');
    const latest = read('v2.json');
    const latestLegacy = read('updates.json');
    publish('stable', '2.0.0');
    publish('beta', '2.2.0-beta.2');
    assert.deepEqual(read('v2.json'), latest);
    assert.deepEqual(read('updates.json'), latestLegacy);
});
