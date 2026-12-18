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
} from "@mui/material";
import {Close as CloseIcon} from "@mui/icons-material";
import {invokeIpc} from "../../ipc";
import {SettingsStatePayload} from "../../../common/application/ipcContract";
import type {SaveError} from '../../../common/ipcContract';
import {Config} from "../../../common/application/configTypes";
import {type PrimitiveAtom, useAtomValue} from "jotai";
import {selectAtom} from "jotai/utils";
import {useConfig, useSettingsState} from "./useIpcBackedCache";
import {SettingsStateAtomProvider} from "./SettingsStateAtomContext";

const dataFiles = [
    {
        id: 'config',
        get label() { return t('config'); },
        get resetLabel() { return t('settings'); },
        get reloadLabel() { return t('reloadConfig'); },
        get reloadPrompt() { return t('confirmReload'); },
        filename: 'config.json',
        reload: () => invokeIpc('config:reload'),
        open: () => invokeIpc('config:open'),
        reset: () => invokeIpc('config:reset'),
    },
    {
        id: 'backendData',
        get label() { return t('backend'); },
        get resetLabel() { return t('backend'); },
        get reloadLabel() { return t('reloadHistory'); },
        get reloadPrompt() { return t('confirmReloadHistory'); },
        filename: 'backendData.json',
        reload: () => invokeIpc('backendData:reload'),
        open: () => invokeIpc('backendData:open'),
        reset: () => invokeIpc('backendData:reset'),
    },
];

type DataFile = (typeof dataFiles)[number];
type FileAction = 'reload' | 'reset';

function saveErrorText(error: SaveError) {
    return typeof error === 'string' ? error : t('fileChanged', {file: error.changedFile});
}

export default function Settings() {
    const {dataAtom: configAtom, loadError, editError, configError, historyError} = useConfig();
    const {
        dataAtom: settingsStateAtom,
        loadError: stateLoadError,
    } = useSettingsState();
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
    const [confirmation, setConfirmation] = useState<{file: DataFile; action: FileAction}>();
    const [confirmationOpen, setConfirmationOpen] = useState(false);
    const [busy, setBusy] = useState(false);
    const [actionError, setActionError] = useState<string>();
    const target = confirmation?.file;
    const reload = confirmation?.action === 'reload';

    function showConfirmation(file: DataFile, action: FileAction) {
        setActionError(undefined);
        setConfirmation({file, action});
        setConfirmationOpen(true);
    }

    function closeConfirmation() {
        if (!busy) setConfirmationOpen(false);
    }

    async function confirmAction() {
        if (!confirmationOpen || !confirmation || busy) return;
        setBusy(true);
        try {
            await confirmation.file[confirmation.action]();
            setConfirmationOpen(false);
        } catch (error) {
            setActionError(error instanceof Error ? error.message : String(error));
        } finally {
            setBusy(false);
        }
    }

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
                                <Button variant="contained" color="error" onClick={() => showConfirmation(file, 'reset')}>
                                    {t('resetFile', {file: file.label})}
                                </Button>
                            </Stack>
                        ))}
                    </Stack>
                )}

                {loadError && <Alert severity="error">{t('loadFailed')}<br/>{loadError}</Alert>}
                {stateLoadError && <Alert severity="error">{t('stateFailed')}<br/>{stateLoadError}</Alert>}
                {editError && (
                    <Alert severity="error">
                        {t('editFailed')}<br/>{typeof editError === 'string' ? editError : t(editError.key)}
                    </Alert>
                )}
                {(configError || historyError) && (
                    <Alert severity="error" sx={{overflowWrap: 'anywhere'}}>
                        <Box sx={{fontWeight: 500}}>{t('unsavedChanges')}</Box>
                        <Box sx={{typography: 'body2', opacity: 0.8, mt: 0.5}}>
                            {configError && <div>{saveErrorText(configError)}</div>}
                            {historyError && <div>{saveErrorText(historyError)}</div>}
                        </Box>
                        <Stack
                            direction="row"
                            sx={{
                                mt: 1.25,
                                gap: 1,
                                flexWrap: 'wrap',
                                '& button': {textTransform: 'none'},
                            }}
                        >
                            <Button
                                size="small"
                                color="inherit"
                                variant="outlined"
                                onClick={() => invokeIpc('storage:retry')}
                            >
                                {t('retry')}
                            </Button>
                            {dataFiles.map(file => (file.id === 'config' ? configError : historyError) && (
                                <Button
                                    key={file.id}
                                    size="small"
                                    color="inherit"
                                    onClick={() => showConfirmation(file, 'reload')}
                                >
                                    {file.reloadLabel}
                                </Button>
                            ))}
                        </Stack>
                    </Alert>
                )}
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

            <Dialog
                open={confirmationOpen}
                onClose={closeConfirmation}
                slotProps={{transition: {onExited: () => setConfirmation(undefined)}}}
                aria-labelledby="file-action-title"
                aria-describedby="file-action-description"
            >
                <DialogTitle id="file-action-title">
                    {reload ? target?.reloadLabel : t('confirmReset', {label: target?.resetLabel ?? ''})}
                </DialogTitle>
                <DialogContent>
                    <DialogContentText id="file-action-description">
                        {reload ? target?.reloadPrompt : t('overwrite', {
                            file: target?.filename ?? '',
                            label: target?.resetLabel ?? '',
                        })}
                    </DialogContentText>
                    {actionError && <Alert severity="error" sx={{mt: 2, overflowWrap: 'anywhere'}}>{actionError}</Alert>}
                </DialogContent>
                <DialogActions>
                    <Button autoFocus disabled={busy} onClick={closeConfirmation}>{t('cancel')}</Button>
                    <Button
                        color="error"
                        variant="contained"
                        disabled={busy}
                        onClick={confirmAction}
                    >
                        {reload ? target?.reloadLabel : t('reset')}
                    </Button>
                </DialogActions>
            </Dialog>
        </Box>
    );
}
