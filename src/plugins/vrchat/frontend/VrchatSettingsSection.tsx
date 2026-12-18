import {useTranslation} from './messages';
import React, {ReactNode} from "react";
import {Alert, AlertColor, Box, Button, FormControl, FormControlLabel, FormHelperText, IconButton, InputAdornment, Stack, Switch, TextField, Typography} from "@mui/material";
import {Delete as DeleteIcon} from "@mui/icons-material";
import {pushItem, removeAt, replaceAt} from "../../../common/arrayDraft";
import {produce} from "immer";
import TextCommitInput from "../../../frontend/components/util/TextCommitInput";
import MyAccordion from "../../../frontend/components/util/MyAccordion";
import NotchedBox from "../../../frontend/components/util/NotchedBox";
import ConnectionStatus from "../../../frontend/components/settings/ConnectionStatus";
import {useAtom, useAtomValue} from "jotai";
import {useSettingsStateAtom} from "../../../frontend/components/settings/SettingsStateAtomContext";
import {selectAtom} from "jotai/utils";

import type {PluginSettingsProps} from '../../../frontend/plugins/Plugin';
import {focusKeyAtom, pluginConfigAtom} from '../../../frontend/utils/atomUtils';
import {PLUGIN_ID, type VrchatConfig} from '../shared/config';

function VrchatSettingsSection({configAtom}: PluginSettingsProps) {
    const t = useTranslation();
    const settingsAtom = React.useMemo(() => pluginConfigAtom<VrchatConfig>(configAtom, PLUGIN_ID), [configAtom]);
    const [expanded, onChange] = React.useState(false);
    const useOscQueryAtom = React.useMemo(() => focusKeyAtom(settingsAtom, 'useOscQuery'), [settingsAtom]);
    const maxLevelParamAtom = React.useMemo(() => focusKeyAtom(settingsAtom, 'maxLevelParam'), [settingsAtom]);
    const vrcConfigDirAtom = React.useMemo(() => focusKeyAtom(settingsAtom, 'vrcConfigDir'), [settingsAtom]);
    const oscProxyAtom = React.useMemo(() => focusKeyAtom(settingsAtom, 'oscProxy'), [settingsAtom]);
    const [advancedExpanded, setAdvancedExpanded] = React.useState(false);
    const [diagnosticsExpanded, setDiagnosticsExpanded] = React.useState(false);
    const settingsStateAtom = useSettingsStateAtom();
    const vrchatAtom = React.useMemo(() => selectAtom(settingsStateAtom, (state) => state.vrchat), [settingsStateAtom]);
    const [useOscQuery, setUseOscQuery] = useAtom(useOscQueryAtom);
    const [maxLevelParam, setMaxLevelParam] = useAtom(maxLevelParamAtom);
    const [vrcConfigDir, setVrcConfigDir] = useAtom(vrcConfigDirAtom);
    const [oscProxy, setOscProxy] = useAtom(oscProxyAtom);
    const vrchat = useAtomValue(vrchatAtom);
    const alerts: {severity: AlertColor; content: ReactNode}[] = [];

    if (vrchat.diagnostics.hapticsDisabled) {
        alerts.push({
            severity: "warning",
            content: t('haptics'),
        });
    }
    if (vrchat.connected && !vrchat.diagnostics.hasSpsZones && !vrchat.diagnostics.hapticsDisabled) {
        alerts.push({
            severity: "warning",
            content: (
                <>
                    {t('noZones')}
                    <a href="https://vrcfury.com/sps/upgrade" target="_blank" rel="noreferrer">{t('upgrade')}</a>{t('upgradeEnd')}
                </>
            ),
        });
    }
    if (vrchat.diagnostics.outdatedAvatarDetected) {
        alerts.push({
            severity: "warning",
            content: t('outdated'),
        });
    }
    if (vrchat.diagnostics.oscEnabled) {
        alerts.push({
            severity: "error",
            content: t('oscDisabled'),
        });
    }
    if (vrchat.diagnostics.selfInteract) {
        alerts.push({
            severity: "error",
            content: t('selfDisabled'),
        });
    }
    if (vrchat.diagnostics.everyoneInteract) {
        alerts.push({
            severity: "warning",
            content: t('restricted'),
        });
    }
    if (!vrchat.diagnostics.loggingFull) {
        alerts.push({
            severity: "warning",
            content: t('logging'),
        });
    }
    if (vrchat.diagnostics.oscStartup) {
        alerts.push({
            severity: "error",
            content: t('startFailed', {reason: vrchat.diagnostics.oscStartupText ?? t('unknownReason')}),
        });
    }
    if (!vrchat.diagnostics.logsFound) {
        alerts.push({
            severity: "warning",
            content: t('noLogs'),
        });
    }

    if (vrchat.diagnostics.oscqueryStatus === 'failedToConnectHttpServer') {
        alerts.push({
            severity: "error",
            content: (
                <>
                    {t('httpFailed')}
                    <Box component="ul" sx={{m: 0, pl: 3}}>
                        <Typography component="li" variant="body2">{t('gameClosed')}</Typography>
                        <Typography component="li" variant="body2">{t('oscOff')}</Typography>
                        <Typography component="li" variant="body2">{t('otherIssue')}</Typography>
                    </Box>
                </>
            ),
        });
    } else if (vrchat.diagnostics.oscqueryStatus === 'vrchatOscqueryBroadcastNotFound') {
        alerts.push({
            severity: "error",
            content: t('broadcast'),
        });
    } else if (vrchat.diagnostics.oscqueryStatus === 'unknownError') {
        alerts.push({
            severity: "error",
            content: t('scanFailed'),
        });
    } else if (vrchat.diagnostics.oscStatus === 'socketStarting') {
        alerts.push({
            severity: "error",
            content: t('starting'),
        });
    } else if (vrchat.diagnostics.oscStatus === 'waitingForFirstPacket') {
        alerts.push({
            severity: "error",
            content: (
                <>
                    {t('firstPacket')}
                    <Box component="ul" sx={{m: 0, pl: 3}}>
                        <Typography component="li" variant="body2">{t('closed')}</Typography>
                        <Typography component="li" variant="body2">{t('noMotion')}</Typography>
                        <Typography component="li" variant="body2">{t('oscOff')}</Typography>
                        <Typography component="li" variant="body2">{t('queryIssue')}</Typography>
                    </Box>
                </>
            ),
        });
    } else if (vrchat.diagnostics.oscStatus === 'stale') {
        alerts.push({
            severity: "error",
            content: (
                <>
                    {t('stale')}
                    <Box component="ul" sx={{m: 0, pl: 3}}>
                        <Typography component="li" variant="body2">{t('gameClosed')}</Typography>
                        <Typography component="li" variant="body2">{t('stationary')}</Typography>
                        <Typography component="li" variant="body2">{t('disabledNow')}</Typography>
                        <Typography component="li" variant="body2">{t('otherIssue')}</Typography>
                    </Box>
                </>
            ),
        });
    }

    if (!vrchat.connected && !alerts.some((alert) => alert.severity === "error")) {
        alerts.push({
            severity: "error",
            content: t('disconnected')
        });
    }

    const diagnosticsText = [
        `OGB OSC: ${vrchat.diagnostics.ogbOscPort ?? t('na')}`,
        `OGB OSCQ: ${vrchat.diagnostics.ogbOscqueryPort ?? t('na')}`,
        `${t('oscStatus')}: ${t(`status.${vrchat.diagnostics.oscStatus}`)}`,
        `${t('bulk')}: ${vrchat.diagnostics.oscqueryWaitingForBulk ? t('waiting') : t('ready')}`,
        `VRC OSCQ: ${vrchat.diagnostics.vrcOscqueryPort ?? t('na')}`,
        `VRC OSC: ${vrchat.diagnostics.vrcOscPort ?? t('na')}`,
        `${t('queryStatus')}: ${t(`status.${vrchat.diagnostics.oscqueryStatus}`)}`,
        `${t('logFiles')}: ${vrchat.diagnostics.logsFound ? t('found') : t('missing')}`,
        `${t('detected')}: ${vrchat.diagnostics.detectedVrcConfigDirs.join(", ") || t('notFound')}`,
    ].join(" | ");

    return (
        <MyAccordion
            expanded={expanded}
            onChange={onChange}
            summary={
                <Stack direction="row" useFlexGap spacing={1} sx={{alignItems: 'center'}}>
                    <ConnectionStatus alerts={alerts} />
                    <Typography variant="h6">VRChat</Typography>
                </Stack>
            }
        >
            <Stack spacing={2}>
                {alerts.map((alert, index) => (
                    <Alert key={index} severity={alert.severity}>
                        {alert.content}
                    </Alert>
                ))}

                <Stack spacing={0}>
                    <MyAccordion
                        expanded={advancedExpanded}
                        onChange={setAdvancedExpanded}
                        sx={{bgcolor: 'action.hover'}}
                        summary={
                            <Stack spacing={0.25}>
                                <Typography variant="subtitle2">{t('advanced')}</Typography>
                                <Typography variant="caption" color="text.secondary">
                                    {t('defaults')}
                                </Typography>
                            </Stack>
                        }
                    >
                        <Stack spacing={2}>
                            <FormControlLabel
                                label={
                                    <Stack spacing={0}>
                                        <Typography>{t('useQuery')}</Typography>
                                        <Typography variant="caption">{t('useQueryHelp')}</Typography>
                                    </Stack>
                                }
                                control={
                                    <Switch
                                        checked={useOscQuery}
                                        onChange={(_, checked) => setUseOscQuery(checked)}
                                    />
                                }
                            />
                            <TextCommitInput
                                value={maxLevelParam ?? ''}
                                label={t('maxLevel')}
                                placeholder={t('parameter')}
                                onCommit={setMaxLevelParam}
                            />
                            <TextCommitInput
                                value={vrcConfigDir ?? ''}
                                label={t('directory')}
                                placeholder={t('auto')}
                                onCommit={setVrcConfigDir}
                            />
                            <NotchedBox label={t('proxy')}>
                                <Stack spacing={1.25}>
                                    <Typography variant="caption" color="text.secondary">
                                        {t('proxyHelp')}
                                    </Typography>
                                    {oscProxy.length === 0 && (
                                        <TextField
                                            size="small"
                                            fullWidth
                                            spellCheck={false}
                                            value=""
                                            placeholder={t('noTargets')}
                                            disabled
                                        />
                                    )}
                                    {oscProxy.map((port, index) => (
                                        <TextCommitInput
                                            key={index}
                                            label={t('target', {n: index + 1})}
                                            value={port}
                                            placeholder={t('ipPort')}
                                            onCommit={value => {
                                                setOscProxy(produce(oscProxy, draft => replaceAt(draft, index, value)));
                                            }}
                                            endAdornment={
                                                <InputAdornment position="end">
                                                    <IconButton
                                                        color="error"
                                                        aria-label={t('removeTarget', {n: index + 1})}
                                                        onClick={() => setOscProxy(produce(oscProxy, draft => removeAt(draft, index)))}
                                                        edge="end"
                                                        size="small"
                                                        sx={{
                                                            width: 28,
                                                            height: 28,
                                                            borderRadius: '50%',
                                                        }}
                                                    >
                                                        <DeleteIcon fontSize="small" />
                                                    </IconButton>
                                                </InputAdornment>
                                            }
                                        />
                                    ))}
                                    <Box>
                                        <Button
                                            variant="outlined"
                                            sx={{textTransform: 'none'}}
                                            onClick={() => setOscProxy(produce(oscProxy, draft => pushItem(draft, '')))}
                                        >
                                            {t('addTarget')}
                                        </Button>
                                    </Box>
                                </Stack>
                            </NotchedBox>
                        </Stack>
                    </MyAccordion>
                    <MyAccordion
                        expanded={diagnosticsExpanded}
                        onChange={setDiagnosticsExpanded}
                        sx={{bgcolor: 'action.hover'}}
                        summary={<Typography variant="subtitle2">{t('diagnostics')}</Typography>}
                    >
                        <Typography variant="caption" color="text.secondary">
                            {diagnosticsText}
                        </Typography>
                    </MyAccordion>
                </Stack>
            </Stack>
        </MyAccordion>
    );
}

export default React.memo(VrchatSettingsSection);
