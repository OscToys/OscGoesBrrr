import React from "react";
import {Box} from "@mui/material";
import type {ConnectionStatus} from "../../utils/connectionStatus";

// Shape differs per status so that color is never the only cue.
// Colors are from the Wong colorblind-safe palette.
const styles = {
    success: {label: "OK", color: "#009E73", shape: <circle cx="6" cy="6" r="5" />},
    warning: {label: "Warning", color: "#E69F00", shape: <path d="M6 0L12 6L6 12L0 6Z" />},
    error: {label: "Error", color: "#D55E00", shape: <rect x="1.5" y="1.5" width="9" height="9" />},
};

export default function ConnectionBubble({status}: {status: ConnectionStatus}) {
    const {label, color, shape} = styles[status];
    return <Box
        component="svg"
        viewBox="0 0 12 12"
        role="img"
        aria-label={label}
        sx={{width: 12, height: 12, flexShrink: 0, fill: color}}
    >
        <title>{label}</title>
        {shape}
    </Box>;
}
