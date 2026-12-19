import {createWriteStream} from 'node:fs';
import {pipeline} from 'node:stream/promises';

export interface Download {
    size: number;
    stream: () => NodeJS.ReadableStream;
}

export async function saveDownload(download: Download, destination: string) {
    const input = download.stream();
    const output = createWriteStream(destination);
    await pipeline(input, output);
    if (output.bytesWritten !== download.size) {
        throw new Error(`Expected ${download.size} update bytes, received ${output.bytesWritten}`);
    }
}
