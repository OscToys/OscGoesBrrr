import {z} from 'zod';
import {resultSchema} from '../common/result';
import {configSchema} from '../common/application/configTypes';
import {settingsSchema} from '../common/application/settingsValidation';

export const parseConfigResult = resultSchema(configSchema, z.string()).parse;
export const parseSettingsStateResult = resultSchema(settingsSchema, z.string()).parse;
