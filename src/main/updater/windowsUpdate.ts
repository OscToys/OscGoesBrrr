import child_process from 'node:child_process';
import {rmSync} from 'node:fs';
import path from 'node:path';
import tmpPromise from 'tmp-promise';
import {type Download, saveDownload} from './download';

export async function prepareWindowsUpdate(
    portableExecutablePath: string | undefined,
    download: Download,
) {
    console.log("Downloading update in background ...");
    const localPath = await tmpPromise.tmpName({
        prefix: "OGB-update-",
        postfix: ".exe",
    });
    const discard = () => {
        try {
            rmSync(localPath, {force: true});
        } catch (error) {
            console.warn('Could not remove staged Windows update', error);
        }
    };
    process.once('exit', discard);
    try {
        await saveDownload(download, localPath);
        const install = () => launchWindowsUpdate(localPath, portableExecutablePath, discard);
        return {install, discard};
    } catch (error) {
        discard();
        throw error;
    } finally {
        process.off('exit', discard);
    }
}

function launchWindowsUpdate(
    stagedExePath: string,
    portableExecutablePath: string | undefined,
    discard: () => void,
) {
    // Launch setup directly from the foreground app. Only cleanup needs a hidden helper.
    let setupPid: number | undefined;
    if (!portableExecutablePath) {
        const setup = child_process.spawn(stagedExePath, ['--updated'], {
            cwd: path.dirname(stagedExePath),
            detached: true,
            stdio: 'ignore',
        });
        setup.once('error', discard);
        setup.unref();
        setupPid = setup.pid;
        if (!setupPid) return;
    }

    // Using cmd.exe by itself is error prone because the quoting behaviour is so bad
    // Using powershell directly doesn't work for some reason when detached: true
    // So... we use cmd.exe to run powershell.exe :shrug:
    const script = `
        $ErrorActionPreference = 'Stop'
        try {
            if (!$env:OGB_DST) {
                Wait-Process -Id $env:OGB_SETUP_PID -ErrorAction SilentlyContinue
            } else {
                for ($i = 0; $i -lt 30; $i++) {
                    try {
                        Move-Item -LiteralPath $env:OGB_SRC -Destination $env:OGB_DST -Force
                        break
                    } catch {
                        if ($i -eq 29) { throw }
                        Start-Sleep -Seconds 1
                    }
                }
                Start-Sleep -Seconds 1
                Start-Process -FilePath $env:OGB_DST -ArgumentList '--updated'
            }
        } finally {
            Remove-Item -LiteralPath $env:OGB_SRC -Force -ErrorAction SilentlyContinue
        }
    `;
    const encoded = Buffer.from(script, "utf16le").toString("base64");
    const command = `powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand ${encoded}`;
    const updater = child_process.spawn(
        "cmd.exe",
        ["/d", "/c", command],
        {
            detached: true,
            stdio: "ignore",
            windowsHide: true,
            env: {
                ...process.env,
                OGB_SRC: stagedExePath,
                OGB_SETUP_PID: setupPid?.toString(),
                OGB_DST: portableExecutablePath ?? '',
            },
        }
    );
    updater.once('error', discard);
    updater.unref();
}
