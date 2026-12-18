import React, {useState} from "react";
import {Button} from "@mui/material";
import PauseIcon from "@mui/icons-material/Pause";
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import {LogBox} from "./StatusBox";
import {t} from "../messages";

export default function DebugLog() {
    const [paused, setPaused] = useState(false);

    return <div className="debugLog">
        <div className="logToolbar">
            <span role="status" className={paused ? 'paused' : 'live'}>
                {paused ? t('logsPaused') : t('logsLive')}
            </span>
            <Button
                size="small"
                variant="outlined"
                startIcon={paused ? <PlayArrowIcon/> : <PauseIcon/>}
                onClick={() => setPaused(!paused)}
                sx={{textTransform: 'none'}}
            >
                {paused ? t('resumeLogs') : t('pauseLogs')}
            </Button>
        </div>
        <LogBox aria-label={t('logs')} paused={paused} onPause={() => setPaused(true)} />
    </div>;
}
