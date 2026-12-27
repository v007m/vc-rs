import type { Client } from '@connectrpc/connect';
import type { EngineService } from '#lib/gen/vibranium/engine/v1/engine_pb.ts';

/** The RPCs that send or explain a request under profiles. */
type Calls = Pick<Client<typeof EngineService>, 'call' | 'explainApi' | 'callStream'>;

/**
 * `client`, with every Call, ExplainApi and CallStream sent under the profiles the environment
 * picker has active (D1699), read at send time. A request that names its own profiles keeps
 * them; the other RPCs pass through untouched.
 */
export function profiled<C extends Calls>(client: C, active: () => readonly string[]): C {
  const under = <R extends { profiles?: string[] }>(request: R): R =>
    request.profiles?.length ? request : { ...request, profiles: [...active()] };
  const call: Calls['call'] = (request, options) => client.call(under(request), options);
  const explainApi: Calls['explainApi'] = (request, options) =>
    client.explainApi(under(request), options);
  // A CallStreamRequest holds nothing but its call.
  const callStream: Calls['callStream'] = ({ call }, options) =>
    client.callStream(call ? { call: under(call) } : {}, options);
  return { ...client, call, explainApi, callStream };
}
