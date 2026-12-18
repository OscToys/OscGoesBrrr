import {t} from '../../messages';
import React from 'react';
import {ErrorOutlineOutlined, ReportProblemOutlined} from '@mui/icons-material';
import type {AlertColor} from '@mui/material';

type Props =
    | {alerts: ReadonlyArray<{severity: AlertColor}>}
    | {status: 'success' | 'warning' | 'error'};

function getStatus(props: Props) {
    if ('status' in props) return props.status;
    if (props.alerts.some(alert => alert.severity === 'error')) return 'error';
    if (props.alerts.some(alert => alert.severity === 'warning')) return 'warning';
    return 'success';
}

export default function ConnectionStatus(props: Props) {
    switch (getStatus(props)) {
        case 'success':
            return <span className="visually-hidden">{t('connected')}</span>;
        case 'warning':
            return <ReportProblemOutlined titleAccess={t('warning')} fontSize="small" color="warning" />;
        case 'error':
            return <ErrorOutlineOutlined titleAccess={t('error')} fontSize="small" color="error" />;
    }
}
