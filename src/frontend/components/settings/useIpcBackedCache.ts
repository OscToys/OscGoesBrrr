import {useEffect, useRef, useState} from 'react';
import {replaceEqualDeep} from '@tanstack/query-core';
import {atom, useStore} from 'jotai';
import {applyPatches, freeze} from 'immer';
import type {Config} from '../../../common/application/configTypes';
import type {SettingsStatePayload} from '../../../common/application/ipcContract';
import type {SaveError} from '../../../common/ipcContract';
import {
    configEditResultSchema,
    configPatches,
    type ConfigSnapshot,
} from '../../../common/application/configEdits';
import {invokeIpc, onIpc} from '../../ipc';
import {parseConfigResult, parseSettingsStateResult} from '../../settingsValidation';

function message(error: unknown) {
    return error instanceof Error ? error.message : String(error);
}

export function useConfig() {
    const store = useStore();
    const dataAtom = useRef(atom<Config | undefined>(undefined)).current;
    const [loadError, setLoadError] = useState<string>();
    const [editError, setEditError] = useState<string | {key: 'settingsChanged'}>();
    const [configError, setConfigError] = useState<SaveError>();
    const [historyError, setHistoryError] = useState<SaveError>();

    useEffect(() => {
        let latest: ConfigSnapshot | undefined;
        let displayed: Config | undefined;
        let pending = 0;
        let replies = Promise.resolve();
        let failed = false;
        let needsSnapshot = false;
        let disposed = false;

        function displayCommitted() {
            if (!latest || disposed) return;
            displayed = freeze(replaceEqualDeep(store.get(dataAtom), latest.config), true);
            latest.config = displayed;
            store.set(dataAtom, displayed);
        }

        function request() {
            void invokeIpc('config:request').catch(error => setLoadError(message(error)));
        }

        function loadSnapshot(snapshot: ConfigSnapshot) {
            if (latest && snapshot.generation < latest.generation) return;
            if (snapshot.generation !== latest?.generation) {
                // A reset or reload supersedes all edits from the previous generation.
                pending = 0;
                replies = Promise.resolve();
                setEditError(undefined);
            } else if (pending) {
                // A disk failure snapshot can already include edits whose replies are in flight.
                return;
            }
            needsSnapshot = false;
            latest = snapshot;
            setLoadError(undefined);
            displayCommitted();
        }

        const offStorage = onIpc('storage:changed', (config, history) => {
            setConfigError(config);
            setHistoryError(history);
        });
        void invokeIpc('storage:request').catch(error => setEditError(message(error)));

        const off = onIpc('config:changed', raw => {
            try {
                const result = parseConfigResult(raw);
                if (!result.ok) return setLoadError(result.error);
                loadSnapshot(result.data);
            } catch (error) {
                setLoadError(message(error));
            }
        });

        const unsubscribe = store.sub(dataAtom, () => {
            const next = store.get(dataAtom);
            if (!latest || !displayed || !next || next === displayed) return;
            const base = displayed;
            const patches = configPatches(base, next);
            displayed = next;
            if (!patches.length) return;

            const {generation} = latest;
            if (pending++ === 0) failed = false;
            // Send immediately, but reconcile replies in edit order even if IPC completes out of order.
            const response = invokeIpc('config:edit', {generation, patches}).then(
                result => ({result}),
                error => ({error}),
            );
            replies = replies.then(async () => {
                const reply = await response;
                if (disposed || generation !== latest?.generation) return;
                try {
                    if ('error' in reply) throw reply.error;
                    const result = configEditResultSchema.parse(reply.result);
                    if (!result.ok) {
                        if (result.snapshot.generation > generation) return loadSnapshot(result.snapshot);
                        if (!failed) {
                            setEditError(result.snapshot.generation === generation ? result.error : {key: 'settingsChanged'});
                        }
                        failed = true;
                        if (result.snapshot.generation === generation) latest = result.snapshot;
                    } else {
                        // A correction or failure may have changed the base of this optimistic edit.
                        const saved = latest.config === base ? next : applyPatches(latest.config, patches);
                        latest.config = result.corrections ? applyPatches(saved, result.corrections) : saved;
                    }
                } catch (error) {
                    // Only a broken IPC exchange leaves us without an authoritative response.
                    setEditError(message(error));
                    failed = true;
                    needsSnapshot = true;
                }
                pending--;
                if (pending) return;
                if (needsSnapshot) {
                    request();
                    return;
                }
                displayCommitted();
                if (!failed) setEditError(undefined);
            });
        });
        request();
        return () => {
            disposed = true;
            unsubscribe();
            offStorage();
            off();
        };
    }, [dataAtom, store]);

    return {dataAtom, loadError, editError, configError, historyError};
}

export function useSettingsState() {
    const store = useStore();
    const dataAtom = useRef(atom<SettingsStatePayload | undefined>(undefined)).current;
    const [loadError, setLoadError] = useState<string>();
    useEffect(() => {
        const off = onIpc('settings-state:changed', raw => {
            try {
                const result = parseSettingsStateResult(raw);
                if (!result.ok) return setLoadError(result.error);
                setLoadError(undefined);
                store.set(dataAtom, previous => freeze(replaceEqualDeep(previous, result.data), true));
            } catch (error) {
                setLoadError(message(error));
            }
        });
        const request = () => {
            void invokeIpc('settings-state:request').catch(error => setLoadError(message(error)));
        };
        request();
        const timer = window.setInterval(request, 100);
        return () => {
            off();
            window.clearInterval(timer);
        };
    }, [dataAtom, store]);
    return {dataAtom, loadError};
}
