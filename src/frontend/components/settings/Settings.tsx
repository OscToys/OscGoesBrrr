import {t} from '../../messages';
import {useEffect, useRef, useState} from 'react';
import React from 'react';
import SettingsBody from "./SettingsBody";
import {
    Alert,
    Box,
    Button,
    Dialog,
    DialogActions,
    DialogContent,
    DialogContentText,
    DialogTitle,
    IconButton,
    Stack,
    Typography,
} from "@mui/material";
import {Close as CloseIcon} from "@mui/icons-material";
import {invokeIpc} from "../../ipc";
import {SettingsStatePayload} from "../../../common/application/ipcContract";
import {Config} from "../../../common/application/configTypes";
import {type PrimitiveAtom, useAtomValue} from "jotai";
import {selectAtom} from "jotai/utils";
import {parseConfigResult, parseSettingsStateResult} from '../../settingsValidation';
import useIpcBackedCache from "./useIpcBackedCache";
import {SettingsStateAtomProvider} from "./SettingsStateAtomContext";

const dataFiles = [
    {
        id: 'config',
        get label() { return t('config'); },
        get resetLabel() { return t('settings'); },
        filename: 'config.json',
        open: () => invokeIpc('config:open'),
        reset: () => invokeIpc('config:reset'),
    },
    {
        id: 'backendData',
        get label() { return t('backend'); },
        get resetLabel() { return t('backend'); },
        filename: 'backendData.json',
        open: () => invokeIpc('backendData:open'),
        reset: () => invokeIpc('backendData:reset'),
    },
];

export default function Settings() {
    const {
        dataAtom: configAtom,
        loadError,
        saveError,
        saveState,
    } = useIpcBackedCache<Config>({
        changeEvent: 'config:changed',
        requestInvoke: 'config:request',
        parseResult: parseConfigResult,
        saveInvoke: 'config:set',
    });
    const {
        dataAtom: settingsStateAtom,
        loadError: stateLoadError,
    } = useIpcBackedCache<SettingsStatePayload>({
        changeEvent: 'settings-state:changed',
        requestInvoke: 'settings-state:request',
        parseResult: parseSettingsStateResult,
        pollMs: 100,
    });
    const hasConfigData = useAtomValue(React.useMemo(() => selectAtom(configAtom, value => value !== undefined), [configAtom]));
    const hasSettingsStateData = useAtomValue(
        React.useMemo(() => selectAtom(settingsStateAtom, value => value !== undefined), [settingsStateAtom]),
    );
    const updateAvailable = useAtomValue(
        React.useMemo(() => selectAtom(settingsStateAtom, value => value?.updateAvailable), [settingsStateAtom]),
    );
    const canShowUpdateAction = updateAvailable !== undefined
        && updateAvailable.status !== 'error';
    const [dismissedUpdateKey, setDismissedUpdateKey] = useState<string | undefined>(undefined);
    const [resetTarget, setResetTarget] = useState<(typeof dataFiles)[number] | undefined>(undefined);
    const [devToolsUnlocked, setDevToolsUnlocked] = useState(false);
    const devSequenceRef = useRef('');

    useEffect(() => {
        const nextKey = updateAvailable
            ? `${updateAvailable.status}:${updateAvailable.version ?? ''}:${updateAvailable.downloadUrl ?? ''}`
            : undefined;
        setDismissedUpdateKey((current) => current === nextKey ? current : undefined);
    }, [updateAvailable]);

    useEffect(() => {
        const onKeyDown = (event: KeyboardEvent) => {
            if (event.ctrlKey || event.altKey || event.metaKey || event.isComposing) return;
            if (event.key.length !== 1) return;
            const target = event.target;
            if (
                target instanceof HTMLInputElement ||
                target instanceof HTMLTextAreaElement ||
                target instanceof HTMLSelectElement ||
                (target instanceof HTMLElement && target.isContentEditable)
            ) {
                return;
            }

            devSequenceRef.current = (devSequenceRef.current + event.key.toLowerCase()).slice(-3);
            if (devSequenceRef.current === 'dev') {
                devSequenceRef.current = '';
                setDevToolsUnlocked((value) => !value);
            }
        };

        window.addEventListener('keydown', onKeyDown);
        return () => window.removeEventListener('keydown', onKeyDown);
    }, []);

    return (
        <Box sx={{p: 2, overflowY: 'auto', height: '100%'}}>
            <Stack spacing={2}>
                {devToolsUnlocked && (
                    <Stack direction={{xs: 'column', sm: 'row'}} spacing={1.25} sx={{alignItems: 'flex-start'}}>
                        {dataFiles.map(file => (
                            <Stack key={file.id} spacing={1}>
                                <Button variant="outlined" onClick={() => file.open()}>
                                    {t('openFile', {file: file.label})}
                                </Button>
                                <Button variant="contained" color="error" onClick={() => setResetTarget(file)}>
                                    {t('resetFile', {file: file.label})}
                                </Button>
                            </Stack>
                        ))}
                    </Stack>
                )}

                {loadError && <Alert severity="error">{t('loadFailed')}<br/>{loadError}</Alert>}
                {stateLoadError && <Alert severity="error">{t('stateFailed')}<br/>{stateLoadError}</Alert>}
                {saveError && <Alert severity="error">{t('saveFailed')}<br/>{saveError}</Alert>}
                {hasSettingsStateData && updateAvailable && dismissedUpdateKey !== `${updateAvailable.status}:${updateAvailable.version ?? ''}:${updateAvailable.downloadUrl ?? ''}` && (
                    <Alert
                        severity={updateAvailable.status === 'error' ? 'error' : 'warning'}
                        action={(
                            <Stack direction="row" spacing={1} sx={{alignItems: 'center'}}>
                                {canShowUpdateAction && (
                                    <Button
                                        color="inherit"
                                        size="small"
                                        disabled={updateAvailable.status === 'downloading'}
                                        onClick={async () => {
                                            if (updateAvailable.status === 'installIpc') {
                                                await invokeIpc('updater:install');
                                                return;
                                            }
                                            window.open(updateAvailable.downloadUrl ?? "https://osc.toys", "_blank");
                                        }}
                                    >
                                        {updateAvailable.status === 'downloading'
                                            ? t('downloading')
                                            : updateAvailable.status === 'installIpc'
                                                ? t('install')
                                                : t('download')}
                                    </Button>
                                )}
                                <IconButton
                                    aria-label={t('dismiss')}
                                    size="small"
                                    color="inherit"
                                    onClick={() => {
                                        setDismissedUpdateKey(`${updateAvailable.status}:${updateAvailable.version ?? ''}:${updateAvailable.downloadUrl ?? ''}`);
                                    }}
                                >
                                    <CloseIcon fontSize="small" />
                                </IconButton>
                            </Stack>
                        )}
                    >
                        {updateAvailable.status === 'error'
                            ? t('updateFailed')
                            : t('update', {version: updateAvailable.version ?? ''})}
                    </Alert>
                )}
                {!hasConfigData && !loadError && (
                    <Alert severity="info">{t('loadingConfig')}</Alert>
                )}
                {hasConfigData && !hasSettingsStateData && !stateLoadError && (
                    <Alert severity="info">{t('loadingSettings')}</Alert>
                )}

                {hasConfigData && hasSettingsStateData && !loadError && !stateLoadError && (
                    <SettingsStateAtomProvider atom={settingsStateAtom as PrimitiveAtom<SettingsStatePayload>}>
                        <SettingsBody
                            configAtom={configAtom as PrimitiveAtom<Config>}
                            settingsStateAtom={settingsStateAtom as PrimitiveAtom<SettingsStatePayload>}
                        />
                    </SettingsStateAtomProvider>
                )}
            </Stack>

            <Box
                sx={{
                    position: 'fixed',
                    top: 12,
                    right: 12,
                    px: 1.25,
                    py: 0.75,
                    borderRadius: 1,
                    bgcolor: 'success.light',
                    border: 1,
                    borderColor: 'success.main',
                    color: 'success.dark',
                    opacity: (saveState === 'saving' || saveState === 'saved') ? 1 : 0,
                    pointerEvents: 'none',
                    transition: 'opacity 0.2s ease',
                }}
            >
                {saveState === 'saving' ? t('saving') : t('saved')}
            </Box>

            <Dialog
                open={resetTarget !== undefined}
                onClose={() => setResetTarget(undefined)}
                aria-labelledby="reset-config-title"
                aria-describedby="reset-config-description"
            >
                <DialogTitle id="reset-config-title">{t('confirmReset', {label: resetTarget?.resetLabel ?? ''})}</DialogTitle>
                <DialogContent>
                    <DialogContentText id="reset-config-description">
                        {t('overwrite', {
                            file: resetTarget?.filename ?? '',
                            label: resetTarget?.resetLabel ?? '',
                        })}
                    </DialogContentText>
                </DialogContent>
                <DialogActions>
                    <Button onClick={() => setResetTarget(undefined)}>{t('cancel')}</Button>
                    <Button
                        color="error"
                        variant="contained"
                        onClick={async () => {
                            await resetTarget?.reset();
                            setResetTarget(undefined);
                        }}
                    >
                        {t('reset')}
                    </Button>
                </DialogActions>
            </Dialog>
        </Box>
    );
}
