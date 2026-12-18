import {z} from 'zod';
import {resultSchema} from '../common/result';
import {configSnapshotSchema} from '../common/application/configEdits';
import {settingsSchema} from '../common/application/settingsValidation';

export const parseConfigResult = resultSchema(configSnapshotSchema, z.string()).parse;
export const parseSettingsStateResult = resultSchema(settingsSchema, z.string()).parse;
