import React, {useEffect, useLayoutEffect, useRef, useState} from "react";
import {invokeIpc, onIpc} from "../ipc";

interface LogBoxProps {
    paused: boolean;
    onPause: () => void;
    'aria-label': string;
}

export function LogBox({paused, onPause, ...rest}: LogBoxProps) {
    const area = useRef<HTMLTextAreaElement>(null);
    const lines = useRef<string[]>([]);
    const dirty = useRef(false);
    const [content, setContent] = useState("");

    useEffect(() => {
        const buffer = lines.current;
        let destroyed = false;
        function trimBuffer() {
            if (buffer.length > 1000) buffer.splice(0, buffer.length - 1000);
            dirty.current = true;
        }

        invokeIpc('log:history').then(history => {
            if (destroyed) return;
            // Live lines may have arrived while the history request was pending.
            buffer.unshift(...history);
            trimBuffer();
        });
        const offLine = onIpc('log:line', text => {
            buffer.push(text);
            trimBuffer();
        });
        return () => {
            offLine();
            destroyed = true;
        };
    }, []);

    // Keep buffering while paused, without replacing the selected text.
    useLayoutEffect(() => {
        if (paused) return;
        function flush() {
            if (!dirty.current) return;
            dirty.current = false;
            setContent(lines.current.join('\n'));
        }
        flush();
        const timer = setInterval(flush, 100);
        return () => clearInterval(timer);
    }, [paused]);

    useLayoutEffect(() => {
        const el = area.current;
        if (!el || paused) return;
        if (el.selectionStart !== el.selectionEnd) {
            el.setSelectionRange(el.value.length, el.value.length);
        }
        el.scrollTop = el.scrollHeight;
    }, [content, paused]);

    useLayoutEffect(() => {
        const el = area.current;
        if (!el || paused) return;
        const checkSelection = () => {
            if (el.selectionStart !== el.selectionEnd) onPause();
        };
        el.addEventListener('selectionchange', checkSelection);
        return () => el.removeEventListener('selectionchange', checkSelection);
    }, [onPause, paused]);

    return <textarea
        style={{flex: 1}}
        readOnly
        spellCheck={false}
        wrap="on"
        onMouseDown={onPause}
        onScroll={({currentTarget: el}) => {
            if (el.scrollTop + el.clientHeight < el.scrollHeight - 1) onPause();
        }}
        value={content}
        ref={area}
        {...rest}
    />;
}
