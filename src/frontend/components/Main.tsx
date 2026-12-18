import {changeLanguage, languagePreference, systemLanguage} from '../language';
import {t} from '../messages';
import React, {useEffect, useState} from "react";
import {PluginRuntimes} from '../plugins/PluginComponents';
import {pluginPages, pluginNavigation} from '../plugins/plugins';
import bannerPath from '../../icons/ogb-banner.svg?no-inline';
import {invokeIpc} from '../ipc';
import Settings from "./settings/Settings";
import classNames from "classnames";
import DebugLog from "./DebugLog";
import {FontAwesomeIcon} from "@fortawesome/react-fontawesome";
import { faDiscord } from "@fortawesome/free-brands-svg-icons";
import {IconDefinition} from "@fortawesome/fontawesome-common-types";
import {faHome, faTerminal} from "@fortawesome/free-solid-svg-icons";
import {MenuItem, Select} from '@mui/material';
import PublicIcon from '@mui/icons-material/Public';
import PageErrorBoundary from "./PageErrorBoundary";

const languageNames = {en: 'English', ja: '日本語'};

export default function Main() {
    const [page,setPage] = useState<string>("home");
    const [version, setVersion] = useState<string>();

    useEffect(() => {
        invokeIpc('app:version').then(setVersion).catch(console.error);
    }, []);

    function SelectButton(id: string, name: string, icon?: IconDefinition, onClick?: ()=>any) {
        return <div onClick={onClick ? onClick : () => setPage(id)} className={classNames({active: page == id})}>
            {icon && <FontAwesomeIcon icon={icon} />}
            <span>{name}</span>
        </div>;
    }

    let pageContent: React.ReactNode = null;
    let pageName = t('unknown');
    if (page == "home") {
        pageName = t('home');
        pageContent = <Settings/>;
    } else if (page == "logs") {
        pageName = t('logs');
        pageContent = <DebugLog/>;
    } else {
        const pluginPage = pluginPages.find(candidate => candidate.id === page);
        if (pluginPage) {
            pageName = pluginPage.label;
            pageContent = <pluginPage.Component />;
        }
    }

    return <div className="mainWindow">
        <PluginRuntimes />

        <header>
            <div className="titleBarDragArea">
                <img src={bannerPath} alt="OscGoesBrrr" draggable={false}/>
            </div>
        </header>

        <div className="leftColumn">
            {SelectButton("home", t('home'), faHome)}
            {SelectButton("logs", t('logs'), faTerminal)}
            {pluginPages.map(page => <React.Fragment key={page.id}>{SelectButton(page.id, page.label, page.icon)}</React.Fragment>)}
            {SelectButton("discord", t('discord'), faDiscord, () => window.open("https://osc.toys/discord", "_blank"))}
            {pluginNavigation.map(item => <React.Fragment key={item.id}>{SelectButton(item.id, item.label, item.icon, () => window.open(item.href, "_blank"))}</React.Fragment>)}
            <footer>
                <div className="version">{version && `v${version}`}</div>
                <Select
                    variant="standard"
                    disableUnderline
                    displayEmpty
                    fullWidth
                    startAdornment={<PublicIcon sx={{
                        position: 'absolute',
                        left: 14,
                        fontSize: 18,
                        pointerEvents: 'none',
                    }} />}
                    inputProps={{'aria-label': t('language')}}
                    value={languagePreference ?? ''}
                    onChange={event => changeLanguage(event.target.value)}
                    sx={{
                        fontSize: 15,
                        '& .MuiSelect-select': {py: 1, px: 5},
                        '& .MuiSelect-icon': {right: 12, fontSize: 20},
                        '&:hover, &.Mui-focused': {bgcolor: 'action.hover'},
                    }}
                    MenuProps={{
                        anchorOrigin: {vertical: 'top', horizontal: 'center'},
                        transformOrigin: {vertical: 'bottom', horizontal: 'center'},
                        marginThreshold: 0,
                        slotProps: {list: {dense: true}},
                    }}
                >
                    <MenuItem value="">{t('system', {language: languageNames[systemLanguage]})}</MenuItem>
                    {Object.entries(languageNames).map(([code, name]) => (
                        <MenuItem key={code} value={code} lang={code}>{name}</MenuItem>
                    ))}
                </Select>
            </footer>
        </div>

        <div className="rightColumn">
            <PageErrorBoundary key={page} pageName={pageName}>
                {pageContent}
            </PageErrorBoundary>
        </div>
    </div>;
}
