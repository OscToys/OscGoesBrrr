import {t} from './messages';
import {atom} from 'jotai';
import {selectAtom} from 'jotai/utils';
import type {OutputPresentation, OutputPresentationAtoms} from '../../../frontend/plugins/Plugin';

export function outputPresentation({outputId: outputIdAtom, info: infoAtom, settings}: OutputPresentationAtoms) {
    const connectedAtom = selectAtom(settings, state => state.intifaceConnected);
    return atom<OutputPresentation | undefined>(get => {
        const outputId = get(outputIdAtom);
        if (!outputId.startsWith('intiface.')) return undefined;
        const info = get(infoAtom);
        const intifaceConnected = get(connectedAtom);
        const alerts: OutputPresentation['alerts'] = [];
        if (info?.name?.toLowerCase().includes("lovense connect")) {
            alerts.push({
                severity: "warning",
                content: t('lovense'),
            });
        }
        if (!info?.connected) {
            alerts.push({
                severity: "error",
                content: intifaceConnected
                    ? t('deviceOffline')
                    : t('deviceUnavailable'),
            });
        }


        return {alerts};
    });
}
