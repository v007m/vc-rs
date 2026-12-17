import api from '../../../../schema/api.schema.json';
import config from '../../../../schema/config.schema.json';
import load from '../../../../schema/load.schema.json';
import rubric from '../../../../schema/rubric.schema.json';
import test from '../../../../schema/test.schema.json';
import type { Kind } from '~/lib/schemas';

export type { Kind };

export const schemas: Record<Kind, Record<string, unknown>> = { test, api, config, load, rubric };

