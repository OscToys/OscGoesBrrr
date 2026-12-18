import {useTranslation} from './messages';
import React from "react";
import {Alert, AlertColor, Box, FormControlLabel, Stack, Switch, Typography} from "@mui/material";
import TextCommitInput from "../../../frontend/components/util/TextCommitInput";
import MyAccordion from "../../../frontend/components/util/MyAccordion";
import ConnectionStatus from "../../../frontend/components/settings/ConnectionStatus";
import {useSettingsStateAtom} from "../../../frontend/components/settings/SettingsStateAtomContext";
import {useAtom, useAtomValue} from "jotai";
import {selectAtom} from "jotai/utils";

import type {PluginSettingsProps} from '../../../frontend/plugins/Plugin';
import {focusKeyAtom, pluginConfigAtom} from '../../../frontend/utils/atomUtils';
import {PLUGIN_ID, type IntifaceConfig} from '../shared/config';

function IntifaceSettingsSection({configAtom}: PluginSettingsProps) {
    const t = useTranslation();
    const settingsAtom = React.useMemo(() => pluginConfigAtom<IntifaceConfig>(configAtom, PLUGIN_ID), [configAtom]);
    const [expanded, onChange] = React.useState(false);
    const intifaceAddressAtom = React.useMemo(() => focusKeyAtom(settingsAtom, 'intifaceAddress'), [settingsAtom]);
    const useIntifaceMdnsAtom = React.useMemo(() => focusKeyAtom(settingsAtom, 'useIntifaceMdns'), [settingsAtom]);
    const settingsStateAtom = useSettingsStateAtom();
    const intifaceConnected = useAtomValue(
        React.useMemo(() => selectAtom(settingsStateAtom, (state) => state.intifaceConnected), [settingsStateAtom]),
    );
    const intifaceAddressOffSubnet = useAtomValue(
        React.useMemo(() => selectAtom(settingsStateAtom, (state) => state.intifaceAddressOffSubnet), [settingsStateAtom]),
    );
    const intifaceConnectedAddress = useAtomValue(
        React.useMemo(() => selectAtom(settingsStateAtom, (state) => state.intifaceConnectedAddress), [settingsStateAtom]),
    );
    const outputs = useAtomValue(
        React.useMemo(() => selectAtom(settingsStateAtom, (state) => state.outputs), [settingsStateAtom]),
    );
    const [intifaceAddress, setIntifaceAddress] = useAtom(intifaceAddressAtom);
    const [useIntifaceMdns, setUseIntifaceMdns] = useAtom(useIntifaceMdnsAtom);
    const alerts: {severity: AlertColor; content: React.ReactNode}[] = [];
    if (!intifaceConnected) {
        if (!useIntifaceMdns && intifaceAddress !== undefined && intifaceAddressOffSubnet) {
            alerts.push({
                severity: "error",
                content: t('subnet'),
            });
        } else {
            alerts.push({
                severity: "error",
                content: useIntifaceMdns ? (
                    <Stack spacing={0.5}>
                        <div>{t('noIntiface')}</div>
                    </Stack>
                ) : t('noIntiface'),
            });
        }
    } else if (!outputs.some((output) => output.connected)) {
        alerts.push({severity: "warning", content: t('noDevices')});
    }

    return (
        <MyAccordion
            expanded={expanded}
            onChange={onChange}
            summary={
                <Stack direction="row" useFlexGap spacing={1} sx={{alignItems: 'center'}}>
                    <ConnectionStatus alerts={alerts} />
                    <Typography variant="h6">Intiface</Typography>
                </Stack>
            }
        >
            <Stack spacing={2}>
                {alerts.map((alert, index) => (
                    <Alert key={index} severity={alert.severity}>{alert.content}</Alert>
                ))}
                <FormControlLabel
                    control={
                        <Switch
                            checked={useIntifaceMdns}
                            onChange={(_, checked) => setUseIntifaceMdns(checked)}
                        />
                    }
                    label={
                        <Stack spacing={0}>
                            <Typography>{t('mdns')}</Typography>
                            <Typography variant="caption">
                                {t('mdnsHelp')}
                            </Typography>
                        </Stack>
                    }
                />
                <TextCommitInput
                    value={useIntifaceMdns ? intifaceConnectedAddress ?? t('searching') : intifaceAddress ?? ''}
                    label={t('server')}
                    placeholder="ws://localhost:12345"
                    disabled={useIntifaceMdns}
                    onCommit={setIntifaceAddress}
                />
            </Stack>
        </MyAccordion>
    );
}

export default React.memo(IntifaceSettingsSection);
