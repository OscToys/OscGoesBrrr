import type * as Core from '../ipcContract';
import type {SettingsStatePayload} from './settingsValidation';
import type {ConfigEdit, ConfigEditResult, ConfigSnapshot} from './configEdits';

export type {SettingsStatePayload};
export type {OutputDeviceInfo} from '../ipcContract';

/** Each plugin augments these contracts in its own shared module. */
export interface IpcInvokeMap extends Core.IpcInvokeMap<ConfigEdit, ConfigEditResult> {}
export interface IpcEventMap extends Core.IpcEventMap<ConfigSnapshot, SettingsStatePayload> {}

export type IpcInvokeChannel = keyof IpcInvokeMap;
export type IpcInvokeArgs<C extends IpcInvokeChannel> = IpcInvokeMap[C]['args'];
export type IpcInvokeResult<C extends IpcInvokeChannel> = IpcInvokeMap[C]['result'];
export type IpcEventChannel = keyof IpcEventMap;
export type IpcEventArgs<C extends IpcEventChannel> = IpcEventMap[C];
