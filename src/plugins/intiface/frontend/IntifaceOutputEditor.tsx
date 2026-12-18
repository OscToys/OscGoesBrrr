import {t} from './messages';
import React, {useMemo, useState} from 'react';
import {Box, Stack, Switch, Typography} from '@mui/material';
import {atom, type PrimitiveAtom, type WritableAtom, useAtom, useAtomValue} from 'jotai';
import {selectAtom} from 'jotai/utils';
import type {OutputEditorProps} from '../../../frontend/plugins/Plugin';
import type {IntifaceOutputConfig} from '../shared/config';
import TextCommitInput from '../../../frontend/components/util/TextCommitInput';
import MyAccordion from '../../../frontend/components/util/MyAccordion';
import OutputLinks from '../../../frontend/components/settings/OutputLinks';
import {focusKeyAtom, focusOptionalKeyAtom} from '../../../frontend/utils/atomUtils';

interface NumberFieldProps {
    label: string;
    valueAtom: WritableAtom<number | undefined, [number | undefined], void>;
    placeholder?: string;
}

function NumberField({label, valueAtom, placeholder}: NumberFieldProps) {
    const [value, setValue] = useAtom(valueAtom);
    return (
        <TextCommitInput
            label={label}
            value={value === undefined ? '' : String(value)}
            placeholder={placeholder}
            onCommit={nextValue => {
                const next = nextValue.trim();
                if (!next) {
                    setValue(undefined);
                    return;
                }
                const parsed = Number(next);
                if (Number.isFinite(parsed)) setValue(parsed);
            }}
        />
    );
}

export default function IntifaceOutputEditor({outputAtom: opaqueOutputAtom, infoAtom}: OutputEditorProps) {
    // Dispatch and validation have already established that this is our device payload.
    const outputAtom = opaqueOutputAtom as PrimitiveAtom<IntifaceOutputConfig>;
    const [advancedExpanded, setAdvancedExpanded] = useState(false);
    const outputLinksAtom = useMemo(() => focusKeyAtom(outputAtom, 'links'), [outputAtom]);
    const preferLinearAtom = useMemo(() => focusKeyAtom(outputAtom, 'preferLinear'), [outputAtom]);
    const [preferLinear, setPreferLinear] = useAtom(preferLinearAtom);
    const linearOutputAtom = useMemo(
        () => atom(get => {
            const info = get(infoAtom);
            return info?.supportsLinearPreference
                ? get(preferLinearAtom) ?? false : Boolean(info?.showLinearActuatorOptions);
        }),
        [infoAtom, preferLinearAtom],
    );
    const linearAtom = useMemo(() => focusKeyAtom(outputAtom, 'linear'), [outputAtom]);
    const linearMaxvAtom = useMemo(() => focusOptionalKeyAtom(linearAtom, 'maxv'), [linearAtom]);
    const linearMaxaAtom = useMemo(() => focusOptionalKeyAtom(linearAtom, 'maxa'), [linearAtom]);
    const linearDurationMultAtom = useMemo(() => focusOptionalKeyAtom(linearAtom, 'durationMult'), [linearAtom]);
    const linearMinAtom = useMemo(() => focusOptionalKeyAtom(linearAtom, 'min'), [linearAtom]);
    const linearMaxAtom = useMemo(() => focusOptionalKeyAtom(linearAtom, 'max'), [linearAtom]);
    const linearRestingPosAtom = useMemo(() => focusOptionalKeyAtom(linearAtom, 'restingPos'), [linearAtom]);
    const linearRestingTimeAtom = useMemo(() => focusOptionalKeyAtom(linearAtom, 'restingTime'), [linearAtom]);
    const linkLevelsAtom = useMemo(
        () => selectAtom(
            infoAtom,
            (info) => info?.lastLinkValues ?? [],
            (a, b) => a.length === b.length && a.every((value, index) => value === b[index]),
        ),
        [infoAtom],
    );
    const info = useAtomValue(infoAtom);
    const showLinearActuatorOptions = Boolean(info?.showLinearActuatorOptions);
    return (
        <>
            <OutputLinks
                linksAtom={outputLinksAtom}
                linkLevelsAtom={linkLevelsAtom}
                linearAtom={linearOutputAtom}
            />
            {(info?.supportsLinearPreference || showLinearActuatorOptions) && (
                <Stack spacing={0}>
                    {info?.supportsLinearPreference && (
                        <MyAccordion
                            expanded={false}
                            onChange={() => {}}
                            sx={{bgcolor: 'action.hover'}}
                            summary={
                                <Stack direction="row" spacing={1} sx={{alignItems: 'center'}}>
                                    <Typography variant="subtitle2">{t('oscillation')}</Typography>
                                    <Switch
                                        size="small"
                                        sx={{my: '-4px'}}
                                        checked={preferLinear ?? false}
                                        onChange={(_e, checked) => setPreferLinear(checked)}
                                        slotProps={{input: {'aria-label': t('preferPosition')}}}
                                    />
                                    <Typography variant="subtitle2">{t('position')}</Typography>
                                </Stack>
                            }
                        />
                    )}
                    {showLinearActuatorOptions && (
                        <MyAccordion
                            expanded={advancedExpanded}
                            onChange={setAdvancedExpanded}
                            sx={{bgcolor: 'action.hover'}}
                            summary={<Typography variant="subtitle2">{t('stroker')}</Typography>}
                        >
                            <Stack spacing={2}>
                                <Box sx={{display: 'grid', gap: 1.5, gridTemplateColumns: 'repeat(auto-fit, minmax(224px, 1fr))'}}>
                                    <NumberField label={t('velocity')} valueAtom={linearMaxvAtom} placeholder="3" />
                                    <NumberField label={t('acceleration')} valueAtom={linearMaxaAtom} placeholder="20" />
                                    <NumberField label={t('duration')} valueAtom={linearDurationMultAtom} placeholder="1" />
                                </Box>
                                <Box sx={{display: 'grid', gap: 1.5, gridTemplateColumns: 'repeat(auto-fit, minmax(160px, 1fr))'}}>
                                    <NumberField label={t('minPosition')} valueAtom={linearMinAtom} placeholder="0" />
                                    <NumberField label={t('maxPosition')} valueAtom={linearMaxAtom} placeholder="1" />
                                    <NumberField label={t('restPosition')} valueAtom={linearRestingPosAtom} placeholder="0" />
                                    <NumberField label={t('restTime')} valueAtom={linearRestingTimeAtom} placeholder="3" />
                                </Box>
                            </Stack>
                        </MyAccordion>
                    )}
                </Stack>
            )}
        </>
    );
}
