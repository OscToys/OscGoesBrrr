import {t} from './messages';
import React, {useEffect, useRef, useState} from "react";
import SearchIcon from '@mui/icons-material/Search';
import {invokeIpc} from "../../../frontend/ipc";
import './AvatarParams.scss';

const Parameter = React.memo(function Parameter({name, value}: {
    name: string;
    value: unknown;
}) {
    return <div>
        <dt>{name}</dt>
        <dd data-boolean={typeof value === 'boolean' ? String(value) : undefined}>
            {String(value)}
        </dd>
    </div>;
});

export default function AvatarParams() {
    const [values, setValues] = useState(new Map<string, unknown>());
    const [query, setQuery] = useState('');
    const list = useRef<HTMLDListElement>(null);

    useEffect(() => {
        let destroyed = false;
        let timer: ReturnType<typeof setTimeout> | undefined;
        async function update() {
            try {
                const status = await invokeIpc("avatarParams:get");
                if (destroyed) return;
                setValues(status);
            } catch (error) {
                if (destroyed) return;
                console.error("Failed to poll avatar params", error);
            } finally {
                if (!destroyed) timer = setTimeout(update, 100);
            }
        }
        update();
        return () => {
            destroyed = true;
            if (timer !== undefined) clearTimeout(timer);
        };
    }, []);

    const tokens = query.toLowerCase().match(/\S+/g) ?? [];
    const names = Array.from(values.keys())
        .filter(name => {
            const lower = name.toLowerCase();
            return tokens.every(token => lower.includes(token));
        })
        .sort((a, b) => a.localeCompare(b));

    return <div className="avatarParams">
        <label>
            <SearchIcon fontSize="small"/>
            <input
                type="search"
                aria-label={t('searchParameters')}
                placeholder={t('searchParameters')}
                value={query}
                onChange={event => {
                    setQuery(event.target.value);
                    if (list.current) list.current.scrollTop = 0;
                }}
            />
            <span>{names.length} / {values.size}</span>
        </label>
        {names.length > 0 ? (
            <dl ref={list}>
                {names.map(name => <Parameter key={name} name={name} value={values.get(name)}/>)}
            </dl>
        ) : (
            <div role="status">
                {values.size === 0 ? <>{t('noData')}<br/>{t('connecting')}</> : t('noMatchingParameters')}
            </div>
        )}
    </div>;
}
