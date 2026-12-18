/// <reference types="node" />
import assert from 'node:assert/strict';
import {readFileSync, readdirSync} from 'node:fs';
import {test} from 'node:test';
import {resolveLanguage} from './language';
import {t} from './messages';
import {t as vr} from '../plugins/vrchat/frontend/messages';

// These calls are checked by TypeScript only.
function checkTranslationKeys() {
    // @ts-expect-error Unknown keys must not compile.
    t('missingTranslation');
    // @ts-expect-error Plugin keys are local to their namespace.
    t('spsPlugs');
    // @ts-expect-error Plugin calls cannot accidentally use core keys.
    vr('home');
}

test('language overrides take precedence over the system locale', () => {
    assert.equal(resolveLanguage(null, 'ja-JP'), 'ja');
    assert.equal(resolveLanguage(null, 'ja'), 'ja');
    assert.equal(resolveLanguage(null, 'fr-FR'), 'en');
    assert.equal(resolveLanguage('en', 'ja-JP'), 'en');
    assert.equal(resolveLanguage('ja', 'en-US'), 'ja');
    assert.equal(resolveLanguage('invalid', 'ja-JP'), 'ja');
});

test('SPS filters and summaries use the selected language and word order', () => {
    assert.equal(t('allItems', {item: vr('sockets')}), 'All Sockets');
    assert.equal(vr('other', {item: vr('plugs')}), 'Other Plugs');
    const item = vr('sockets', {lng: 'ja'});
    assert.equal(t('allItems', {item, lng: 'ja'}), 'すべてのソケット');
    assert.equal(vr('other', {item, lng: 'ja'}), '相手のソケット');
    assert.equal(t('openFile', {file: 'A&B'}), 'Open A&B');
});

test('file conflict warnings keep the filename in both languages', () => {
    for (const file of ['config.json', 'backendData.json']) {
        assert.ok(t('fileChanged', {file, lng: 'en'}).includes(file + ' changed on disk'));
        assert.ok(t('fileChanged', {file, lng: 'ja'}).includes(file + ' が変更されました'));
    }
});

test('link counts follow the plural rules of the selected language', () => {
    assert.equal(t('linkCount', {count: 0}), '0 links');
    assert.equal(t('linkCount', {count: 1}), '1 link');
    assert.equal(t('linkCount', {count: 2}), '2 links');
    assert.equal(t('linkCount', {count: 1, lng: 'ja'}), 'リンク1件');
    assert.equal(t('linkCount', {count: 2, lng: 'ja'}), 'リンク2件');
});

function catalogShape(catalog: unknown, locale: string) {
    const categories = new Intl.PluralRules(locale).resolvedOptions().pluralCategories;
    const messages = new Map<string, string[]>();
    const plurals = new Map<string, Set<string>>();

    function visit(group: unknown, prefix: string) {
        assert.ok(group && typeof group === 'object' && !Array.isArray(group), prefix);
        for (const [name, value] of Object.entries(group)) {
            const path = prefix + name;
            if (typeof value !== 'string') {
                visit(value, path + '.');
                continue;
            }
            assert.ok(value.trim(), path);
            const tokens = /{{\s*(\w+)\s*}}/g;
            const params = Array.from(value.matchAll(tokens), match => match[1]!).sort();
            assert.doesNotMatch(value.replace(tokens, ''), /[{}]/, path);
            const plural = path.match(/^(.+)_(zero|one|two|few|many|other)$/);
            if (!plural) {
                assert.ok(!messages.has(path), path);
                messages.set(path, params);
                continue;
            }
            const key = plural[1]!;
            if (!plurals.has(key)) {
                assert.ok(!messages.has(key), key);
                plurals.set(key, new Set());
                messages.set(key, params);
            }
            assert.deepEqual(params, messages.get(key), path);
            plurals.get(key)!.add(plural[2]!);
        }
    }

    visit(catalog, '');
    for (const [key, forms] of plurals) {
        assert.deepEqual(forms, new Set(categories), key);
    }
    return {messages, plurals: new Set(plurals.keys())};
}

function checkCatalogs(en: unknown, ja: unknown) {
    assert.deepEqual(catalogShape(ja, 'ja'), catalogShape(en, 'en'));
}

const plugins = new URL('../plugins/', import.meta.url);
const directories = [
    new URL('./locales/', import.meta.url),
    ...readdirSync(plugins, {withFileTypes: true})
        .filter(entry => entry.isDirectory())
        .map(entry => new URL(entry.name + '/frontend/locales/', plugins)),
];
for (const directory of directories) {
    test(`matching translations in ${directory.pathname}`, () => {
        const read = (file: string) => JSON.parse(readFileSync(new URL(file, directory), 'utf8'));
        checkCatalogs(read('en.json'), read('ja.json'));
    });
}

test('catalog checks reject missing keys, changed placeholders and incorrect plurals', () => {
    assert.throws(() => checkCatalogs({title: 'Title'}, {}));
    assert.throws(() => checkCatalogs({label: '{{item}}'}, {label: '{{name}}'}));
    assert.throws(() => catalogShape({links_other: '{{count}} links'}, 'en'));
    assert.throws(() => catalogShape({links_one: '{{count}}件', links_other: '{{count}}件'}, 'ja'));
});
