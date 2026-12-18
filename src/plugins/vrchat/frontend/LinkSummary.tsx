import {t} from './messages';
import React, {type ReactNode} from 'react';
import {faArrowsLeftRight} from '@fortawesome/free-solid-svg-icons';
import {FontAwesomeIcon} from '@fortawesome/react-fontawesome';
import type {OutputLink} from '../../../common/application/configTypes';
import {isVrchatLink, isZoneLink} from '../shared/config';

export function summarizeSelection(link: OutputLink): string {
    if (!isZoneLink(link)) return '';
    const include = link.filter.include.map(value => value.trim()).filter(Boolean);
    const exclude = link.filter.exclude.map(value => value.trim()).filter(Boolean);
    return include.length || exclude.length
        ? [...include, ...exclude.map(value => `-${value}`)].join(', ')
        : t('all');
}

export function summarizeLink(link: OutputLink): ReactNode {
    if (!isVrchatLink(link)) return '';
    if (link.kind === 'vrchat.avatarParameter') return link.parameter.trim() || t('unset');
    const targets: string[] = [];
    const opposing = link.kind === 'vrchat.sps.plug' ? link.sockets
        : link.kind === 'vrchat.sps.socket' ? link.plugs : undefined;
    const opposingLabel = link.kind === 'vrchat.sps.plug' ? t('sockets') : t('plugs');
    if (opposing && opposing.mode !== 'off' && opposing.others) targets.push(t('other', {item: opposingLabel}));
    if (link.hands.mode !== 'off' && link.hands.others) targets.push(t('otherHands'));
    // Matching types are others-only, regardless of the stored party flags.
    if (link.kind === 'vrchat.sps.plug' && link.plugs.mode !== 'off') targets.push(t('otherPlugs'));
    if (link.kind === 'vrchat.sps.socket' && link.sockets.mode !== 'off') targets.push(t('otherSockets'));
    if (opposing && opposing.mode !== 'off' && opposing.self) targets.push(t('mine', {item: opposingLabel}));
    if (link.hands.mode !== 'off' && link.hands.self) targets.push(t('myHands'));
    return <>
        {summarizeSelection(link)}
        {' '}
        <FontAwesomeIcon icon={faArrowsLeftRight} style={{verticalAlign: 'middle', margin: '0 0.25rem'}} />
        {' '}
        {targets.join(', ') || t('none')}
    </>;
}
