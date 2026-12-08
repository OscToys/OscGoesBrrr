import {AlertColor} from "@mui/material";

export type ConnectionStatus = "success" | "warning" | "error";

export function getConnectionStatus(
    alerts: ReadonlyArray<{severity: AlertColor}>,
): ConnectionStatus {
    if (alerts.some((alert) => alert.severity === "error")) return "error";
    if (alerts.some((alert) => alert.severity === "warning")) return "warning";
    return "success";
}
